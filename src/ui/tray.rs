use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use gpui_kit::{App, Window};

use crate::ui::theme::TrayTitleMode;

pub const MENU_ID_SHOW: &str = "ag:show";
pub const MENU_ID_LAUNCH_IDE: &str = "ag:launch_ide";
pub const MENU_ID_SWITCH_NEXT: &str = "ag:switch_next";
pub const MENU_ID_SWITCH_PREFIX: &str = "ag:switch:";
pub const MENU_ID_REFRESH_QUOTAS: &str = "ag:refresh_quotas";
pub const MENU_ID_TOGGLE_PRIVACY: &str = "ag:toggle_privacy";
pub const MENU_ID_OPEN_APPEARANCE: &str = "ag:open_appearance";
pub const MENU_ID_QUIT: &str = "ag:quit";

/// 托盘快捷切号子菜单最多展示的健康账号数（防菜单过长）。
pub const MAX_QUICK_SWITCH_ITEMS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowMainWindow,
    LaunchIde,
    SwitchNextAccount,
    SwitchAccount(String),
    RefreshAllQuotas,
    TogglePrivacyMask,
    OpenAppearanceSettings,
    Quit,
}

/// 快捷切换子菜单中的单条账号摘要（调用方须已完成隐私脱敏）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayAccountEntry {
    pub account_id: String,
    pub display_label: String,
    pub tier: String,
    pub five_h_pct: Option<i32>,
    pub weekly_pct: Option<i32>,
    pub is_active: bool,
    pub starred: bool,
}

/// 由 `Workspace` 派生并已完成脱敏的托盘/菜单栏快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraySnapshot {
    pub title_mode: TrayTitleMode,
    pub privacy_masked: bool,
    pub active_label: Option<String>,
    pub active_tier: Option<String>,
    pub active_five_h_pct: Option<i32>,
    pub active_weekly_pct: Option<i32>,
    pub active_reset_hint: String,
    pub route_port: u16,
    pub route_proxy_name: Option<String>,
    pub route_listening: bool,
    pub recommended_next_label: Option<String>,
    pub quick_switch_accounts: Vec<TrayAccountEntry>,
}

/// 可单元测试的托盘菜单与标题纯渲染模型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayViewModel {
    pub title: Option<String>,
    pub tooltip: String,
    pub status_line: String,
    pub route_line: String,
    pub next_item_label: Option<String>,
    pub privacy_item_label: String,
    pub quick_switch_items: Vec<(String, String, bool)>,
    pub signature: String,
}

fn format_quota_pair(five_h: Option<i32>, weekly: Option<i32>) -> Option<String> {
    match (five_h, weekly) {
        (Some(h), Some(w)) => Some(format!("5H {h}% · W {w}%")),
        (Some(h), None) => Some(format!("5H {h}%")),
        (None, Some(w)) => Some(format!("W {w}%")),
        (None, None) => None,
    }
}

/// 基于已脱敏 `TraySnapshot` 生成菜单栏标题、悬停提示与各菜单项文案。
pub fn build_tray_view_model(snap: &TraySnapshot) -> TrayViewModel {
    let title = match snap.title_mode {
        TrayTitleMode::Off => None,
        TrayTitleMode::Compact => {
            let primary = snap.active_five_h_pct.or(snap.active_weekly_pct);
            primary.map(|pct| {
                let p = pct.clamp(0, 100);
                if p <= 20 {
                    format!("⚠ {p}%")
                } else {
                    format!("{p}%")
                }
            })
        }
        TrayTitleMode::Dual => match (snap.active_five_h_pct, snap.active_weekly_pct) {
            (Some(h), Some(w)) => {
                let h = h.clamp(0, 100);
                let w = w.clamp(0, 100);
                let warn = if h.min(w) <= 20 { "⚠ " } else { "" };
                Some(format!("{warn}5H {h}% · W {w}%"))
            }
            (Some(h), None) => Some(format!("5H {}%", h.clamp(0, 100))),
            (None, Some(w)) => Some(format!("W {}%", w.clamp(0, 100))),
            (None, None) => None,
        },
    };

    let quota_pair = format_quota_pair(snap.active_five_h_pct, snap.active_weekly_pct);
    let status_line = match &snap.active_label {
        Some(label) => {
            let mut parts = vec![label.clone()];
            if let Some(ref tier) = snap.active_tier
                && !tier.trim().is_empty()
                && tier != "UNKNOWN"
            {
                parts.push(tier.clone());
            }
            if let Some(ref q) = quota_pair {
                parts.push(q.clone());
            }
            if !snap.active_reset_hint.trim().is_empty() {
                parts.push(snap.active_reset_hint.trim().to_string());
            }
            parts.join(" · ")
        }
        None => "当前未识别激活账号".to_string(),
    };

    let route_line = if snap.route_port == 0 {
        "独立路由待初始化".to_string()
    } else if snap.route_listening {
        match &snap.route_proxy_name {
            Some(name) if !name.trim().is_empty() => format!("路由 :{} → {}", snap.route_port, name),
            _ => format!("路由 :{} 待绑定出口", snap.route_port),
        }
    } else {
        format!("路由 :{} 未监听", snap.route_port)
    };

    let tooltip = match (&snap.active_label, &quota_pair) {
        (Some(label), Some(q)) => format!("agy-route · {label} · {q}"),
        (Some(label), None) => format!("agy-route · {label}"),
        (None, _) => "agy-route · Antigravity 账号与代理隔离".to_string(),
    };

    let next_item_label = snap
        .recommended_next_label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|label| format!("接力下一健康账号（{label}）"));

    let privacy_item_label = if snap.privacy_masked {
        "✓ 账号隐私遮蔽（点击关闭）".to_string()
    } else {
        "账号隐私遮蔽（点击开启）".to_string()
    };

    let quick_switch_items: Vec<(String, String, bool)> = snap
        .quick_switch_accounts
        .iter()
        .take(MAX_QUICK_SWITCH_ITEMS)
        .map(|acc| {
            let prefix = if acc.is_active {
                "● "
            } else if acc.starred {
                "★ "
            } else {
                "○ "
            };
            let q = format_quota_pair(acc.five_h_pct, acc.weekly_pct)
                .map(|s| format!(" · {s}"))
                .unwrap_or_default();
            let tier = if acc.tier.is_empty() || acc.tier == "UNKNOWN" {
                String::new()
            } else {
                format!(" · {}", acc.tier)
            };
            let label = format!("{prefix}{}{tier}{q}", acc.display_label);
            let enabled = !acc.is_active;
            (acc.account_id.clone(), label, enabled)
        })
        .collect();

    let signature = format!(
        "{:?}|{}|{}|{}|{}|{}|{}|{:?}",
        title,
        tooltip,
        status_line,
        route_line,
        next_item_label.as_deref().unwrap_or(""),
        privacy_item_label,
        snap.privacy_masked,
        quick_switch_items
    );

    TrayViewModel {
        title,
        tooltip,
        status_line,
        route_line,
        next_item_label,
        privacy_item_label,
        quick_switch_items,
        signature,
    }
}

/// 将菜单事件 ID 解析为 `TrayAction`（供原生事件回调与单测共用）。
pub fn action_for_menu_id(id: &str) -> Option<TrayAction> {
    if let Some(account_id) = id.strip_prefix(MENU_ID_SWITCH_PREFIX) {
        if !account_id.is_empty() {
            return Some(TrayAction::SwitchAccount(account_id.to_string()));
        }
        return None;
    }
    match id {
        MENU_ID_SHOW => Some(TrayAction::ShowMainWindow),
        MENU_ID_LAUNCH_IDE => Some(TrayAction::LaunchIde),
        MENU_ID_SWITCH_NEXT => Some(TrayAction::SwitchNextAccount),
        MENU_ID_REFRESH_QUOTAS => Some(TrayAction::RefreshAllQuotas),
        MENU_ID_TOGGLE_PRIVACY => Some(TrayAction::TogglePrivacyMask),
        MENU_ID_OPEN_APPEARANCE => Some(TrayAction::OpenAppearanceSettings),
        MENU_ID_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
static TRAY_SENDER: Mutex<Option<mpsc::Sender<TrayAction>>> = Mutex::new(None);
static TRAY_RECEIVER: Mutex<Option<mpsc::Receiver<TrayAction>>> = Mutex::new(None);
static LAST_TRAY_SIGNATURE: Mutex<Option<String>> = Mutex::new(None);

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

#[cfg(any(windows, target_os = "macos"))]
fn build_native_menu(vm: &TrayViewModel) -> tray_icon::menu::Menu {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let menu = Menu::new();
    let status = MenuItem::new(&vm.status_line, false, None);
    let route = MenuItem::new(&vm.route_line, false, None);
    let _ = menu.append(&status);
    let _ = menu.append(&route);
    let _ = menu.append(&PredefinedMenuItem::separator());

    let launch_ide =
        MenuItem::with_id(MENU_ID_LAUNCH_IDE, "通过独立路由启动 Antigravity", true, None);
    let _ = menu.append(&launch_ide);

    if let Some(ref next_label) = vm.next_item_label {
        let next_item = MenuItem::with_id(MENU_ID_SWITCH_NEXT, next_label, true, None);
        let _ = menu.append(&next_item);
    }

    if !vm.quick_switch_items.is_empty() {
        let submenu = Submenu::new("快捷切换并重启 Antigravity", true);
        for (acc_id, label, enabled) in &vm.quick_switch_items {
            let item = MenuItem::with_id(
                format!("{MENU_ID_SWITCH_PREFIX}{acc_id}"),
                label,
                *enabled,
                None,
            );
            let _ = submenu.append(&item);
        }
        let _ = menu.append(&submenu);
    }

    let refresh = MenuItem::with_id(MENU_ID_REFRESH_QUOTAS, "刷新全部配额", true, None);
    let _ = menu.append(&refresh);
    let _ = menu.append(&PredefinedMenuItem::separator());

    let privacy = MenuItem::with_id(MENU_ID_TOGGLE_PRIVACY, &vm.privacy_item_label, true, None);
    let appearance =
        MenuItem::with_id(MENU_ID_OPEN_APPEARANCE, "外观与主题设置…", true, None);
    let show = MenuItem::with_id(MENU_ID_SHOW, "打开 agy-route 主界面", true, None);
    let _ = menu.append(&privacy);
    let _ = menu.append(&appearance);
    let _ = menu.append(&show);
    let _ = menu.append(&PredefinedMenuItem::separator());

    let quit = MenuItem::with_id(MENU_ID_QUIT, "退出（同时停止本地桥接）", true, None);
    let _ = menu.append(&quit);
    menu
}

pub fn init() {
    let (tx, rx) = mpsc::channel::<TrayAction>();
    if let Ok(mut slot) = TRAY_SENDER.lock() {
        *slot = Some(tx);
    }
    if let Ok(mut slot) = TRAY_RECEIVER.lock() {
        *slot = Some(rx);
    }
    if let Ok(mut sig) = LAST_TRAY_SIGNATURE.lock() {
        *sig = None;
    }

    #[cfg(any(windows, target_os = "macos"))]
    {
        use tray_icon::{
            Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
            menu::MenuEvent,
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

        MenuEvent::set_event_handler(Some(|event: MenuEvent| {
            if let Some(action) = action_for_menu_id(event.id.0.as_str()) {
                emit_action(action);
            }
        }));

        let vm = build_tray_view_model(&TraySnapshot::default());
        let menu = build_native_menu(&vm);
        let rgba = render_brand_icon_rgba(64);
        let menu_on_left_click = cfg!(target_os = "macos");
        if let Ok(icon) = TrayIconImage::from_rgba(rgba, 64, 64)
            && let Ok(tray) = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(menu_on_left_click)
                .with_tooltip(&vm.tooltip)
                .with_icon(icon)
                .build()
        {
            TRAY_INSTANCE.with(|cell| {
                *cell.borrow_mut() = Some(tray);
            });
            TRAY_AVAILABLE.store(true, Ordering::Relaxed);
            if let Ok(mut sig) = LAST_TRAY_SIGNATURE.lock() {
                *sig = Some(vm.signature);
            }
        }
    }
}

/// 按最新快照幂等刷新菜单栏标题、悬停提示与动态菜单（内容未变时零 AppKit 调用）。
pub fn update_state(snapshot: &TraySnapshot) {
    if !is_available() {
        return;
    }
    let vm = build_tray_view_model(snapshot);
    if let Ok(sig) = LAST_TRAY_SIGNATURE.lock()
        && sig.as_deref() == Some(vm.signature.as_str())
    {
        return;
    }

    #[cfg(any(windows, target_os = "macos"))]
    {
        let menu = build_native_menu(&vm);
        TRAY_INSTANCE.with(|cell| {
            if let Some(tray) = cell.borrow().as_ref() {
                tray.set_menu(Some(Box::new(menu)));
                let _ = tray.set_tooltip(Some(&vm.tooltip));
                #[cfg(target_os = "macos")]
                tray.set_title(vm.title.as_deref());
            }
        });
    }

    if let Ok(mut sig) = LAST_TRAY_SIGNATURE.lock() {
        *sig = Some(vm.signature);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_view_model_formats_modes_warning_and_actions() {
        let mut snap = TraySnapshot {
            title_mode: TrayTitleMode::Compact,
            privacy_masked: true,
            active_label: Some("a***@gmail.com".into()),
            active_tier: Some("PRO".into()),
            active_five_h_pct: Some(15),
            active_weekly_pct: Some(64),
            active_reset_hint: "18:30 重置".into(),
            route_port: 18921,
            route_proxy_name: Some("US-01".into()),
            route_listening: true,
            recommended_next_label: Some("b***".into()),
            quick_switch_accounts: (0..10)
                .map(|i| TrayAccountEntry {
                    account_id: format!("acc-{i}"),
                    display_label: format!("u{i}***@gmail.com"),
                    tier: "PRO".into(),
                    five_h_pct: Some(90 - i),
                    weekly_pct: Some(80 - i),
                    is_active: i == 0,
                    starred: i == 1,
                })
                .collect(),
        };

        let vm = build_tray_view_model(&snap);
        assert_eq!(vm.title.as_deref(), Some("⚠ 15%"));
        assert!(vm.tooltip.contains("a***@gmail.com"));
        assert!(vm.status_line.contains("5H 15% · W 64%"));
        assert!(vm.status_line.contains("18:30 重置"));
        assert_eq!(vm.route_line, "路由 :18921 → US-01");
        assert_eq!(
            vm.next_item_label.as_deref(),
            Some("接力下一健康账号（b***）")
        );
        assert!(vm.privacy_item_label.contains("✓"));
        assert_eq!(vm.quick_switch_items.len(), MAX_QUICK_SWITCH_ITEMS);
        assert!(!vm.quick_switch_items[0].2, "active item should be disabled");
        assert!(vm.quick_switch_items[1].1.starts_with("★ "));

        snap.title_mode = TrayTitleMode::Dual;
        let dual_vm = build_tray_view_model(&snap);
        assert_eq!(dual_vm.title.as_deref(), Some("⚠ 5H 15% · W 64%"));

        snap.title_mode = TrayTitleMode::Off;
        let off_vm = build_tray_view_model(&snap);
        assert!(off_vm.title.is_none());

        assert_eq!(
            action_for_menu_id("ag:switch:acc-7"),
            Some(TrayAction::SwitchAccount("acc-7".into()))
        );
        assert_eq!(action_for_menu_id("ag:switch:"), None);
        assert_eq!(
            action_for_menu_id(MENU_ID_OPEN_APPEARANCE),
            Some(TrayAction::OpenAppearanceSettings)
        );
    }
}
