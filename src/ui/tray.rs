use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use gpui_kit::{App, Window};

pub const MENU_ID_SHOW: &str = "ag:show";
pub const MENU_ID_LAUNCH_IDE: &str = "ag:launch_ide";
pub const MENU_ID_QUIT: &str = "ag:quit";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowMainWindow,
    LaunchIde,
    Quit,
}

static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
static TRAY_SENDER: Mutex<Option<mpsc::Sender<TrayAction>>> = Mutex::new(None);
static TRAY_RECEIVER: Mutex<Option<mpsc::Receiver<TrayAction>>> = Mutex::new(None);

#[cfg(any(windows, target_os = "macos"))]
thread_local! {
    static TRAY_INSTANCE: std::cell::RefCell<Option<tray_icon::TrayIcon>> = const { std::cell::RefCell::new(None) };
}

static TRAY_ICON_64_RGBA: &[u8] = include_bytes!("../../assets/icons/tray-64.rgba");

/// 返回内嵌的 64×64 高清原创双轨路由品牌图标 RGBA 数据。
pub fn render_brand_icon_rgba(size: u32) -> Vec<u8> {
    if size == 64 && TRAY_ICON_64_RGBA.len() == 64 * 64 * 4 {
        return TRAY_ICON_64_RGBA.to_vec();
    }
    // 兜底缩放（仅单元测试或非 64 尺寸调用时）
    let mut buf = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        let sy = ((y as f32 / size as f32) * 64.0).min(63.0) as usize;
        for x in 0..size {
            let sx = ((x as f32 / size as f32) * 64.0).min(63.0) as usize;
            let src = (sy * 64 + sx) * 4;
            let dst = ((y * size + x) * 4) as usize;
            buf[dst..dst + 4].copy_from_slice(&TRAY_ICON_64_RGBA[src..src + 4]);
        }
    }
    buf
}

pub fn init() {
    let (tx, rx) = mpsc::channel::<TrayAction>();
    if let Ok(mut slot) = TRAY_SENDER.lock() {
        *slot = Some(tx);
    }
    if let Ok(mut slot) = TRAY_RECEIVER.lock() {
        *slot = Some(rx);
    }

    #[cfg(any(windows, target_os = "macos"))]
    {
        use tray_icon::{
            Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
            menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
        };

        #[cfg(windows)]
        TrayIconEvent::set_event_handler(Some(|event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                emit_action(TrayAction::ShowMainWindow);
            }
        }));
        #[cfg(not(windows))]
        let _ = (
            std::mem::size_of::<MouseButton>(),
            std::mem::size_of::<MouseButtonState>(),
            std::mem::size_of::<TrayIconEvent>(),
        );

        MenuEvent::set_event_handler(Some(|event: MenuEvent| match event.id.0.as_str() {
            MENU_ID_SHOW => emit_action(TrayAction::ShowMainWindow),
            MENU_ID_LAUNCH_IDE => emit_action(TrayAction::LaunchIde),
            MENU_ID_QUIT => emit_action(TrayAction::Quit),
            _ => {}
        }));

        let menu = Menu::new();
        let show = MenuItem::with_id(MENU_ID_SHOW, "打开 agy-route 主界面", true, None);
        let launch_ide =
            MenuItem::with_id(MENU_ID_LAUNCH_IDE, "通过独立路由启动 Antigravity", true, None);
        let quit = MenuItem::with_id(MENU_ID_QUIT, "退出（同时停止本地桥接）", true, None);
        let _ = menu.append(&show);
        let _ = menu.append(&launch_ide);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit);

        let rgba = render_brand_icon_rgba(64);
        let menu_on_left_click = cfg!(target_os = "macos");
        if let Ok(icon) = TrayIconImage::from_rgba(rgba, 64, 64)
            && let Ok(tray) = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(menu_on_left_click)
                .with_tooltip("agy-route · Antigravity 账号与代理隔离")
                .with_icon(icon)
                .build()
        {
            TRAY_INSTANCE.with(|cell| {
                *cell.borrow_mut() = Some(tray);
            });
            TRAY_AVAILABLE.store(true, Ordering::Relaxed);
        }
    }
}

pub fn emit_action(action: TrayAction) {
    if let Ok(guard) = TRAY_SENDER.lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.send(action);
    }
}

pub fn try_recv() -> Vec<TrayAction> {
    let Ok(guard) = TRAY_RECEIVER.lock() else {
        return Vec::new();
    };
    let Some(rx) = guard.as_ref() else {
        return Vec::new();
    };
    rx.try_iter().collect()
}

pub fn is_available() -> bool {
    TRAY_AVAILABLE.load(Ordering::Relaxed)
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn LoadImageW(
        hinst: isize,
        name: *const u16,
        img_type: u32,
        cx: i32,
        cy: i32,
        fu_load: u32,
    ) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
}

/// 将 EXE 内嵌的多分辨率 `app.ico` 应用到 Win32 窗口标题栏与任务栏图标。
pub fn apply_window_icon(window: &Window) {
    #[cfg(windows)]
    if let Some(hwnd) = extract_hwnd(window) {
        const IMAGE_ICON: u32 = 1;
        const LR_DEFAULTCOLOR: u32 = 0x0000;
        const WM_SETICON: u32 = 0x0080;
        const ICON_SMALL: usize = 0;
        const ICON_BIG: usize = 1;
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            // winres 默认将主图标写入资源 ID 1
            let res_id = 1usize as *const u16;
            let big = LoadImageW(hinst, res_id, IMAGE_ICON, 64, 64, LR_DEFAULTCOLOR);
            let small = LoadImageW(hinst, res_id, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR);
            if big != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, big);
            }
            if small != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
fn extract_hwnd(window: &Window) -> Option<isize> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

pub fn hide_window(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    {
        let _ = cx;
        if let Some(hwnd) = extract_hwnd(window) {
            const SW_HIDE: i32 = 0;
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            return;
        }
        window.minimize_window();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        cx.hide();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = cx;
        window.minimize_window();
    }
}

pub fn show_window(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    {
        let _ = cx;
        if let Some(hwnd) = extract_hwnd(window) {
            const SW_SHOW: i32 = 5;
            const SW_RESTORE: i32 = 9;
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
        }
    }
    #[cfg(not(windows))]
    {
        cx.activate(true);
    }
    window.activate_window();
}
