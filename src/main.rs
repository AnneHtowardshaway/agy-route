#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui_kit::component::Root;
use gpui_kit::*;

use agy_route::core::storage::Store;
use agy_route::daemon::{BackendCmd, BackendHandle};
use agy_route::ui::{assets::AppAssets, theme, tray, workspace::Workspace};

#[cfg(windows)]
fn acquire_single_instance_or_wakeup(control_port: u16) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;

    let lock_path = std::env::temp_dir().join(format!("agy-route-{control_port}.lock"));
    match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(&lock_path)
    {
        Ok(file) => Some(file),
        Err(_) => {
            agy_route::cli::wake_daemon_window(control_port);
            None
        }
    }
}

#[cfg(unix)]
fn acquire_single_instance_or_wakeup(control_port: u16) -> Option<std::fs::File> {
    use std::os::unix::io::AsRawFd;

    const LOCK_EX: i32 = 0x02;
    const LOCK_NB: i32 = 0x04;
    unsafe extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }

    let lock_path = std::env::temp_dir().join(format!("agy-route-{control_port}.lock"));
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    else {
        agy_route::cli::wake_daemon_window(control_port);
        return None;
    };
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if rc == 0 {
        Some(file)
    } else {
        agy_route::cli::wake_daemon_window(control_port);
        None
    }
}

fn handle_launch_ide_shortcut(extra_args: &[String]) -> ! {
    let store = Store::open_default().expect("failed to initialize agy-route local store");
    let settings = store.load_settings().unwrap_or_default();
    if let Err(err) = agy_route::cli::ensure_daemon_and_launch_ide_with_args(&settings, extra_args)
    {
        // 若当前账号未绑定出口、找不到 Antigravity 或发生错误，唤醒主窗口并尽量给出原因
        tracing::warn!(error = %err, "launch-ide shortcut failed");
        agy_route::cli::wake_daemon_window(settings.control_port);
        std::process::exit(1);
    }
    std::process::exit(0);
}

fn main() {
    // 0. 桌面免 TUN 直启快捷方式专用入口（无黑框、自动拉起托盘守护并经 18921 动态路由启动 Antigravity，透传目录/文件参数）
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--launch-ide") {
        let extra_args: Vec<String> = args
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(i, _)| *i != pos)
            .map(|(_, a)| a.clone())
            .collect();
        handle_launch_ide_shortcut(&extra_args);
    }

    // 1. CLI 子命令优先走无窗口控制台路径
    if let Some(code) = agy_route::cli::try_run_cli(&args) {
        std::process::exit(code);
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let store = Store::open_default().expect("failed to initialize agy-route local store");
    let settings = store.load_settings().unwrap_or_default();

    #[cfg(any(windows, unix))]
    let _instance_guard = match acquire_single_instance_or_wakeup(settings.control_port) {
        Some(guard) => guard,
        None => return,
    };

    let start_minimized = args.iter().any(|a| a == "--minimized" || a == "--hidden");
    let is_dark = settings.theme.eq_ignore_ascii_case("dark");
    // 启动路径自愈已统一收口至 daemon::heal_deployed_paths_on_startup 单点串行执行，避免与主线程并发争抢注册表/.lnk/shims
    let backend = BackendHandle::spawn(store);

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::install(is_dark, cx);
            tray::init();
            if !start_minimized {
                cx.activate(true);
            }

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.), px(820.)),
                    cx,
                ))),
                window_min_size: Some(size(px(1080.), px(680.))),
                show: !start_minimized,
                ..WindowOptions::default()
            };

            let backend_for_win = backend.clone();
            cx.open_window(options, move |window, cx| {
                window.set_window_title("agy-route");
                tray::apply_window_icon(window);
                let workspace = cx.new(|cx| Workspace::new(Some(backend_for_win.clone()), window, cx));
                let ws_weak = workspace.downgrade();
                let backend_close = backend_for_win.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    let close_action = ws_weak
                        .upgrade()
                        .map(|ws| ws.read(cx).settings.close_action.clone())
                        .unwrap_or_else(|| "tray".into());
                    if close_action == "exit" || !tray::is_available() {
                        backend_close.send(BackendCmd::Shutdown);
                        cx.quit();
                        true
                    } else {
                        tray::hide_window(window, cx);
                        false
                    }
                });
                cx.new(|cx| Root::new(workspace, window, cx))
            })
            .expect("failed to open agy-route window");

            #[cfg(target_os = "macos")]
            if start_minimized {
                cx.hide();
            }
        });
}
