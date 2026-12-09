use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::core::discovery::detect_antigravity;
use crate::core::fingerprint::desktop_user_data_dir;
use crate::core::models::{AppSettings, SwitchTarget};

const SCRUB_ENV_EXACT: &[&str] = &[
    "ELECTRON_RUN_AS_NODE",
    "NODE_OPTIONS",
    "ANTIGRAVITY_LS_ADDRESS",
    "ANTIGRAVITY_CSRF_TOKEN",
    "ANTIGRAVITY_AGENTAPI_EXE",
    "AGY_POWERTOOLS_VERSION",
    "AGY_POWERTOOLS_PROXY_SPEC",
    "AGY_RELAUNCH_FROM_CMD",
];

const SCRUB_ENV_PREFIXES: &[&str] = &[
    "ANTIGRAVITY_SIDECAR_",
    "AGY_PROXY_",
    "AGY_RELAUNCH_",
    "AGY_ONBOARDING_",
];

/// 返回所有待注入的 9 项进程级代理环境变量（大小写全覆 + `NODE_USE_ENV_PROXY=1`，防 Go / Node undici / Chromium 读取差异）。
pub fn proxy_env_pairs(local_port: u16) -> Vec<(&'static str, String)> {
    let url = format!("http://127.0.0.1:{local_port}");
    let no_proxy = "localhost,127.0.0.1,::1".to_string();
    vec![
        ("HTTP_PROXY", url.clone()),
        ("HTTPS_PROXY", url.clone()),
        ("ALL_PROXY", url.clone()),
        ("http_proxy", url.clone()),
        ("https_proxy", url.clone()),
        ("all_proxy", url),
        ("NO_PROXY", no_proxy.clone()),
        ("no_proxy", no_proxy),
        ("NODE_USE_ENV_PROXY", "1".to_string()),
    ]
}

/// 生成可在 PowerShell 中直接粘贴执行的环境变量片段。
pub fn format_powershell_env_snippet(local_port: u16, email: &str) -> String {
    let url = format!("http://127.0.0.1:{local_port}");
    format!(
        "# agy-route isolated proxy for {email}\n\
         $env:HTTP_PROXY = '{url}'\n\
         $env:HTTPS_PROXY = '{url}'\n\
         $env:ALL_PROXY = '{url}'\n\
         $env:NO_PROXY = '127.0.0.1,localhost,::1'\n"
    )
}

/// 定位真正的 `agy.exe`（优先用户配置 → `%LOCALAPPDATA%\agy\bin\agy.exe` → 跳过受管 shims 目录的 PATH → `agy.exe`）。
/// 绝不回退到无后缀的 `"agy"`，防止用户开启「将 agy 指向 agys」后递归调用 `agy.cmd`。
pub fn find_agy_executable(settings: &AppSettings) -> PathBuf {
    let custom = settings.agy_executable.trim();
    if !custom.is_empty() && Path::new(custom).exists() {
        return PathBuf::from(custom);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("agy").join("bin").join("agy.exe");
        if p.exists() {
            return p;
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let dir_lower = dir.to_string_lossy().to_ascii_lowercase();
            if dir_lower.ends_with("\\shims")
                || dir_lower.ends_with("/shims")
                || dir_lower.contains(".agy-route")
                || dir_lower.contains(".agy-switch")
            {
                continue;
            }
            let cand = dir.join("agy.exe");
            if cand.is_file() {
                return cand;
            }
        }
    }
    PathBuf::from("agy.exe")
}

/// 定位新版 Antigravity 桌面端或 IDE 可执行文件（6 级多源自动探测 + PE 版本优选）。
pub fn find_desktop_executable(target: SwitchTarget, settings: &AppSettings) -> Option<PathBuf> {
    detect_antigravity(target, settings).path
}

/// 运行中 Antigravity 客户端的托管状态诊断快照（用于防绕开检测与一键托管重启）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdeRuntimeStatus {
    pub running: bool,
    /// 是否经免 TUN 启动器携带 `--proxy-server=http://127.0.0.1:<router_port>` 启动
    pub managed: bool,
    /// `DevToolsActivePort` 是否就绪（支持原生前端注入与自动换号监测）
    pub cdp_ready: bool,
    pub running_exe: Option<PathBuf>,
    pub running_pids: Vec<u32>,
    pub managed_port: Option<u16>,
}

/// 检查当前运行的 Antigravity 客户端是否经过免 TUN 路由托管（零外网流量）。
pub fn inspect_ide_runtime(target: SwitchTarget, expected_router_port: u16) -> IdeRuntimeStatus {
    let mut sys = System::new();
    let refresh = ProcessRefreshKind::new()
        .with_exe(UpdateKind::Always)
        .with_cmd(UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, refresh);

    let self_pid = std::process::id();
    let mut running_pids = Vec::new();
    let mut running_exe: Option<PathBuf> = None;
    let mut managed = false;
    let mut managed_port: Option<u16> = None;
    let mut saw_main_cmd = false;

    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        let exe_path = proc_.exe().map(Path::to_path_buf);
        let exe_lower = exe_path
            .as_deref()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_self_or_manager(&name, &exe_lower) || is_language_server_image(&name) {
            continue;
        }
        let is_ag_binary = name == "antigravity.exe"
            || name == "antigravity ide.exe"
            || (exe_lower.contains("antigravity") && !name.starts_with("agy"));
        if !is_ag_binary {
            continue;
        }
        let is_ide = is_ide_path(&exe_lower) || is_ide_path(&name);
        let matches = match target {
            SwitchTarget::Ide => is_ide,
            SwitchTarget::Classic => !is_ide,
            SwitchTarget::Agy => false,
        };
        if !matches {
            continue;
        }

        running_pids.push(p);
        if running_exe.is_none() {
            running_exe = exe_path;
        }

        let cmd_args: Vec<String> = proc_
            .cmd()
            .iter()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        let is_child_proc = cmd_args.iter().any(|a| a.starts_with("--type="));
        if !is_child_proc && !cmd_args.is_empty() {
            saw_main_cmd = true;
        }
        for arg in &cmd_args {
            let lower = arg.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("--proxy-server=") {
                if let Some(port) = extract_loopback_proxy_port(rest) {
                    if port == expected_router_port {
                        managed = true;
                        managed_port = Some(port);
                    }
                }
            }
        }
    }

    let cdp_ready = desktop_user_data_dir(target)
        .ok()
        .and_then(|d| std::fs::read_to_string(d.join("DevToolsActivePort")).ok())
        .and_then(|raw| raw.lines().next().and_then(|l| l.trim().parse::<u16>().ok()))
        .map(|port| {
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
                Duration::from_millis(80),
            )
            .is_ok()
        })
        .unwrap_or(false);

    // 若权限原因导致读不到任何主进程 cmd，且 CDP 正在监听，则保守视为托管（避免误报）
    if !running_pids.is_empty() && !saw_main_cmd && !managed && cdp_ready {
        managed = true;
    }

    IdeRuntimeStatus {
        running: !running_pids.is_empty(),
        managed,
        cdp_ready,
        running_exe,
        running_pids,
        managed_port,
    }
}

fn extract_loopback_proxy_port(raw: &str) -> Option<u16> {
    let clean = raw.trim().trim_matches('"');
    let rest = clean
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| clean.strip_prefix("socks5://127.0.0.1:"))
        .or_else(|| clean.strip_prefix("127.0.0.1:"))?;
    let port_part = rest.split(['/', ';', ' ']).next().unwrap_or(rest);
    port_part.parse::<u16>().ok()
}

fn is_self_or_manager(name_lower: &str, exe_lower: &str) -> bool {
    name_lower.contains("agy-route")
        || exe_lower.contains("agy-route")
        || name_lower.contains("agy-switch")
        || exe_lower.contains("agy-switch")
        || name_lower.contains("ag-switch")
        || exe_lower.contains("ag-switch")
        || name_lower.contains("antigravity-tools")
        || exe_lower.contains("antigravity-tools")
        || name_lower.contains("antigravity-manager")
        || exe_lower.contains("antigravity-manager")
}

fn is_ide_path(s_lower: &str) -> bool {
    s_lower.contains("antigravity ide")
        || s_lower.contains("antigravity-ide")
        || s_lower.contains("antigravity_ide")
}

/// 检测是否有活跃的 `agy.exe` CLI 进程（防止切号后旧会话退出回写覆盖 Keyring）。
pub fn list_running_agy_pids() -> Vec<u32> {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All);
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        let exe = proc_
            .exe()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_self_or_manager(&name, &exe) {
            continue;
        }
        if name == "agy.exe" || name == "agy" {
            pids.push(p);
        }
    }
    pids
}

fn is_language_server_image(name_lower: &str) -> bool {
    name_lower == "language_server.exe"
        || name_lower == "language_server"
        || (name_lower.starts_with("language_server") && name_lower.ends_with(".exe"))
}

fn is_antigravity_app_image(name_lower: &str) -> bool {
    name_lower == "antigravity.exe"
        || name_lower == "antigravity ide.exe"
        || name_lower == "antigravity"
}

fn is_antigravity_ls_path(exe_lower: &str) -> bool {
    if exe_lower.is_empty() {
        return false;
    }
    let norm = exe_lower.replace('/', "\\");
    // 明确排除其他常见同名前缀 LSP 宿主（Windsurf / Codeium / Cursor）
    if norm.contains("\\windsurf\\")
        || norm.contains("\\codeium\\")
        || norm.contains("\\cursor\\")
    {
        return false;
    }
    norm.contains("\\antigravity\\resources\\")
        || norm.contains("\\antigravity\\extensions\\")
        || norm.contains("\\antigravity ide\\")
        || norm.contains("\\.gemini\\antigravity")
        || norm.contains("\\programs\\antigravity\\")
}

/// 精准识别运行中的 Antigravity 桌面端/IDE 主进程（不含 language_server）。
pub fn list_running_app_pids(target: SwitchTarget) -> Vec<u32> {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All);
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        let exe = proc_
            .exe()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_self_or_manager(&name, &exe) || is_language_server_image(&name) {
            continue;
        }
        if !is_antigravity_app_image(&name) {
            continue;
        }
        let is_ide = is_ide_path(&exe) || is_ide_path(&name);
        let matches = match target {
            SwitchTarget::Ide => is_ide,
            SwitchTarget::Classic => !is_ide,
            SwitchTarget::Agy => false,
        };
        if matches {
            pids.push(p);
        }
    }
    pids
}

/// 精准识别属于 Antigravity 的 `language_server*.exe` 进程（校验父进程或安装目录，避免误杀 Windsurf/Codeium 等无关 LSP）。
pub fn list_running_language_server_pids() -> Vec<u32> {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All);
    let self_pid = std::process::id();

    let mut ag_pids = std::collections::HashSet::new();
    let mut ag_roots: Vec<String> = Vec::new();
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        if is_antigravity_app_image(&name) {
            ag_pids.insert(p);
            if let Some(parent) = proc_.exe().and_then(|x| x.parent()) {
                let root = parent
                    .to_string_lossy()
                    .replace('/', "\\")
                    .to_ascii_lowercase();
                if !root.is_empty() && !ag_roots.contains(&root) {
                    ag_roots.push(root);
                }
            }
        }
    }

    let mut pids = Vec::new();
    for (pid, proc_) in sys.processes() {
        let p = pid.as_u32();
        if p == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        let exe = proc_
            .exe()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_self_or_manager(&name, &exe) || !is_language_server_image(&name) {
            continue;
        }
        let parent_is_ag = proc_
            .parent()
            .map(|pp| ag_pids.contains(&pp.as_u32()))
            .unwrap_or(false);
        let exe_norm = exe.replace('/', "\\");
        let under_ag_root = !exe_norm.is_empty()
            && ag_roots.iter().any(|r| exe_norm.starts_with(r));
        if parent_is_ag || under_ag_root || is_antigravity_ls_path(&exe_norm) {
            pids.push(p);
        }
    }
    pids
}

/// 精准识别运行中的 Antigravity 桌面端/IDE 主进程与孤儿 `language_server` 进程。
pub fn list_running_desktop_pids(target: SwitchTarget) -> Vec<u32> {
    let mut pids = list_running_app_pids(target);
    if matches!(target, SwitchTarget::Classic | SwitchTarget::Ide) {
        for p in list_running_language_server_pids() {
            if !pids.contains(&p) {
                pids.push(p);
            }
        }
    }
    pids
}

fn taskkill_pids(pids: &[u32], force: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        for pid in pids {
            let mut args = Vec::new();
            if force {
                args.push("/F".to_string());
            }
            args.push("/PID".to_string());
            args.push(pid.to_string());
            args.push("/T".to_string());
            let _ = Command::new("taskkill")
                .creation_flags(CREATE_NO_WINDOW)
                .args(&args)
                .output();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (pids, force);
    }
}

/// Fail-Closed 优雅关闭 Antigravity 主进程并彻底清扫 `language_server*.exe`：
/// 1. 先优雅关闭主进程（让 Electron 触发 `before-quit` 保存对话布局与状态）；
/// 2. 超时强杀主进程与残留 `language_server*.exe`；
/// 3. 退净后额外等待 350ms 释放文件锁；若仍有残留（例如提权进程无法关闭），返回 Err 阻断切号以防凭据串号。
pub fn close_desktop_processes(target: SwitchTarget, timeout_secs: u64) -> Result<usize> {
    let app_pids = list_running_app_pids(target);
    let ls_initial = list_running_language_server_pids();
    let initial_count = app_pids.len() + ls_initial.len();
    if initial_count == 0 {
        return Ok(0);
    }

    let graceful_secs = (timeout_secs / 3).clamp(3, 5);
    if !app_pids.is_empty() {
        taskkill_pids(&app_pids, false);
        let deadline = Instant::now() + Duration::from_secs(graceful_secs);
        while Instant::now() < deadline {
            if list_running_app_pids(target).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let stuck_app = list_running_app_pids(target);
        if !stuck_app.is_empty() {
            taskkill_pids(&stuck_app, true);
            let force_deadline = Instant::now() + Duration::from_secs(timeout_secs.max(4));
            while Instant::now() < force_deadline {
                if list_running_app_pids(target).is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }

    // 单独清扫任何残留孤儿 language_server*.exe（防止后台 Token 刷新回写覆盖新 Keyring）
    let remaining_ls = list_running_language_server_pids();
    if !remaining_ls.is_empty() {
        taskkill_pids(&remaining_ls, false);
        let ls_grace = Instant::now() + Duration::from_secs(2);
        while Instant::now() < ls_grace {
            if list_running_language_server_pids().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let stuck_ls = list_running_language_server_pids();
        if !stuck_ls.is_empty() {
            taskkill_pids(&stuck_ls, true);
            let ls_force = Instant::now() + Duration::from_secs(4);
            while Instant::now() < ls_force {
                if list_running_language_server_pids().is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }

    // Fail-Closed 复核
    let still_running = list_running_desktop_pids(target);
    if !still_running.is_empty() {
        bail!(
            "无法关闭残留 Antigravity / language_server 进程 (PID {:?})，已中止凭据写入以防串号（请手动关闭或检查提权进程）",
            still_running
        );
    }

    std::thread::sleep(Duration::from_millis(350));
    Ok(initial_count)
}

/// 仅对新拉起的桌面端进程清洗残留环境并注入 8 项代理变量、`--proxy-server`、`--remote-debugging-port=0` 与可选 `GODEBUG=http2client=0`。
pub fn launch_desktop_with_proxy(
    target: SwitchTarget,
    local_port: u16,
    settings: &AppSettings,
) -> Result<PathBuf> {
    launch_desktop_with_proxy_args(target, local_port, settings, &[])
}

/// 带附加命令行参数（如工作区目录/文件路径透传）免 TUN 拉起 Antigravity。
pub fn launch_desktop_with_proxy_args(
    target: SwitchTarget,
    local_port: u16,
    settings: &AppSettings,
    extra_args: &[String],
) -> Result<PathBuf> {
    let exe = find_desktop_executable(target, settings).ok_or_else(|| {
        anyhow!(
            "未找到 Antigravity ({}) 可执行文件，请在设置中指定路径或确认已安装 Antigravity",
            target.as_str()
        )
    })?;

    let mut cmd = Command::new(&exe);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }

    // 清洗可能来自嵌套环境或插件的脏变量
    for (k, v) in std::env::vars() {
        let upper = k.to_ascii_uppercase();
        if SCRUB_ENV_EXACT.contains(&upper.as_str())
            || SCRUB_ENV_PREFIXES.iter().any(|p| upper.starts_with(p))
            || (!settings.ide_force_http1 && upper == "GODEBUG" && v.trim() == "http2client=0")
        {
            cmd.env_remove(&k);
        }
    }

    cmd.arg("--remote-debugging-port=0");
    cmd.arg("--force-webrtc-ip-handling-policy=disable_non_proxied_udp");
    cmd.arg("--disable-quic");
    cmd.arg(format!("--proxy-server=http://127.0.0.1:{local_port}"));
    cmd.arg("--proxy-bypass-list=localhost;127.0.0.1;[::1]");
    cmd.arg("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE localhost, EXCLUDE 127.0.0.1, EXCLUDE ::1");
    let safe_extra = sanitize_ide_launch_args(extra_args)?;
    for arg in safe_extra {
        cmd.arg(arg);
    }
    for (k, v) in proxy_env_pairs(local_port) {
        cmd.env(k, v);
    }
    if settings.ide_force_http1 {
        cmd.env("GODEBUG", "http2client=0");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    cmd.spawn()
        .with_context(|| format!("拉起 {} 失败", exe.display()))?;
    Ok(exe)
}

/// Windows 桌面直启快捷方式路径：`%USERPROFILE%\Desktop\Antigravity 启动器.lnk`。
pub fn ide_shortcut_path() -> Result<PathBuf> {
    let desktop = dirs::desktop_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Desktop")))
        .ok_or_else(|| anyhow!("无法定位 Windows 桌面目录"))?;
    Ok(desktop.join("Antigravity 启动器.lnk"))
}

/// Windows 开始菜单直启快捷方式路径：`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Antigravity 启动器.lnk`。
pub fn ide_start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|appdata| {
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Antigravity 启动器.lnk")
    })
}

/// 兼容旧版名称 `Antigravity (免TUN).lnk`（用于平滑迁移与卸载清理）。
fn legacy_ide_shortcut_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(desktop) = dirs::desktop_dir().or_else(|| dirs::home_dir().map(|h| h.join("Desktop"))) {
        out.push(desktop.join("Antigravity (免TUN).lnk"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        out.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Antigravity (免TUN).lnk"),
        );
    }
    out
}

pub fn is_ide_shortcut_installed() -> bool {
    ide_shortcut_path().map(|p| p.exists()).unwrap_or(false)
        || legacy_ide_shortcut_paths().iter().any(|p| p.exists())
}

/// 检查已安装的桌面「Antigravity 启动器」快捷方式是否仍指向当前 `agy-route.exe`（并自动迁移旧版 `Antigravity (免TUN).lnk`）；
/// 仅在快捷方式已存在且路径不匹配或仍为旧名时才触发写入，常规冷启动仅做一次字节读取（<0.5ms）。
pub fn heal_ide_shortcut_if_stale(settings: &AppSettings) -> bool {
    #[cfg(windows)]
    {
        let has_legacy = legacy_ide_shortcut_paths().iter().any(|p| p.exists());
        let Ok(lnk_path) = ide_shortcut_path() else {
            return false;
        };
        if !lnk_path.exists() {
            if has_legacy {
                return install_ide_shortcut(settings).is_ok();
            }
            return false;
        }
        if has_legacy {
            return install_ide_shortcut(settings).is_ok();
        }
        let Ok(expected_gui) = crate::core::autostart::resolve_gui_executable() else {
            return false;
        };
        let expected_key = expected_gui
            .to_string_lossy()
            .trim()
            .replace('/', "\\")
            .to_ascii_lowercase();
        let Ok(bytes) = std::fs::read(&lnk_path) else {
            return false;
        };
        let found = crate::core::discovery::extract_exe_paths_from_lnk_bytes(
            &bytes,
            "agy-route.exe",
        );
        let already_matches = found.iter().any(|p| {
            p.to_string_lossy()
                .trim()
                .replace('/', "\\")
                .to_ascii_lowercase()
                == expected_key
        });
        if already_matches {
            return false;
        }
        install_ide_shortcut(settings).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = settings;
        false
    }
}

#[cfg(windows)]
fn create_lnk_file(lnk_path: &Path, launcher_exe: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if let Some(parent) = lnk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let icon_loc = format!("{},0", launcher_exe.display());
    let work_dir = launcher_exe
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let ps = "$ws = New-Object -ComObject WScript.Shell; \
              $s = $ws.CreateShortcut($env:AG_LNK_PATH); \
              $s.TargetPath = $env:AG_LNK_TARGET; \
              $s.Arguments = '--launch-ide'; \
              $s.WorkingDirectory = $env:AG_LNK_WORKDIR; \
              $s.IconLocation = $env:AG_LNK_ICON; \
              $s.Description = 'agy-route 按号独立路由启动 Antigravity'; \
              $s.Save()";

    let out = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .env("AG_LNK_PATH", lnk_path)
        .env("AG_LNK_TARGET", launcher_exe)
        .env("AG_LNK_WORKDIR", &work_dir)
        .env("AG_LNK_ICON", &icon_loc)
        .output()
        .context("调用 PowerShell 创建快捷方式失败")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("创建快捷方式失败: {}", err.trim());
    }
    Ok(())
}

/// 仅当系统实际存在 `agy.exe` 可执行文件时返回其路径（用于初始化向导与状态检测）。
pub fn detect_agy_cli_path(settings: &AppSettings) -> Option<PathBuf> {
    let p = find_agy_executable(settings);
    if p.is_file() { Some(p) } else { None }
}

/// 在桌面与开始菜单创建无黑框免 TUN 直启快捷方式：双击后经 `agy-route.exe --launch-ide` 自动确保 `18921` 动态路由在线并拉起 Antigravity。
pub fn install_ide_shortcut(settings: &AppSettings) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let current_exe = std::env::current_exe().context("获取当前可执行文件路径失败")?;
        // 若由 agy-route-cli.exe 调用，优先指向同目录无黑框的 agy-route.exe
        let launcher_exe = if current_exe
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("agy-route-cli.exe") || s.eq_ignore_ascii_case("agy-switch-cli.exe"))
            .unwrap_or(false)
        {
            let gui = current_exe.with_file_name("agy-route.exe");
            if gui.exists() { gui } else { current_exe }
        } else {
            current_exe
        };

        let _ = settings;
        let lnk_path = ide_shortcut_path()?;
        create_lnk_file(&lnk_path, &launcher_exe)?;
        if let Some(start_menu_lnk) = ide_start_menu_shortcut_path() {
            let _ = create_lnk_file(&start_menu_lnk, &launcher_exe);
        }
        for old in legacy_ide_shortcut_paths() {
            if old.exists() {
                let _ = std::fs::remove_file(&old);
            }
        }
        Ok(lnk_path)
    }
    #[cfg(not(windows))]
    {
        let _ = settings;
        bail!("仅支持 Windows 平台")
    }
}

pub fn remove_ide_shortcut() -> Result<bool> {
    let mut removed = false;
    let p = ide_shortcut_path()?;
    if p.exists() {
        std::fs::remove_file(&p)
            .with_context(|| format!("移除桌面快捷方式失败: {}", p.display()))?;
        removed = true;
    }
    if let Some(sm) = ide_start_menu_shortcut_path() {
        if sm.exists() {
            let _ = std::fs::remove_file(&sm);
            removed = true;
        }
    }
    for old in legacy_ide_shortcut_paths() {
        if old.exists() {
            let _ = std::fs::remove_file(&old);
            removed = true;
        }
    }
    Ok(removed)
}

fn ps_single_quote_escape(raw: &str) -> String {
    raw.replace('\'', "''")
}

/// 将 PowerShell 脚本文本编码为 UTF-16LE Base64，供 `-EncodedCommand` 使用。
/// 彻底避免 Windows Terminal (`wt.exe`) 把脚本中的 `;` 当成多子命令分隔符而拉起一堆终端。
pub fn encode_powershell_utf16le(script: &str) -> String {
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    STANDARD.encode(bytes)
}

/// 弹出已注入专属代理环境变量的新终端窗口（优先 Windows Terminal，回退 PowerShell），自动启动 `agy`。
pub fn launch_agy_terminal_window(
    email: &str,
    local_port: u16,
    auto_continue: bool,
    settings: &AppSettings,
) -> Result<()> {
    let agy_exe = find_agy_executable(settings);
    let agy_str = ps_single_quote_escape(&agy_exe.to_string_lossy());
    // wt.exe 的 --title 若包含 `;` 也会触发子命令切分，因此替换掉分号
    let title = format!("agy · {email} · 127.0.0.1:{local_port}").replace(';', " ");
    let title_ps = ps_single_quote_escape(&title);
    let email_ps = ps_single_quote_escape(email);
    let proxy_url = format!("http://127.0.0.1:{local_port}");
    let workdir = if !settings.default_workspace_dir.trim().is_empty()
        && Path::new(settings.default_workspace_dir.trim()).is_dir()
    {
        settings.default_workspace_dir.trim().to_string()
    } else {
        dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "C:\\".to_string())
    };
    let agy_args = if auto_continue { " --continue" } else { "" };

    let ps_script = format!(
        "$Host.UI.RawUI.WindowTitle = '{title_ps}'\n\
         $env:HTTP_PROXY = '{proxy_url}'\n\
         $env:HTTPS_PROXY = '{proxy_url}'\n\
         $env:ALL_PROXY = '{proxy_url}'\n\
         $env:http_proxy = '{proxy_url}'\n\
         $env:https_proxy = '{proxy_url}'\n\
         $env:all_proxy = '{proxy_url}'\n\
         $env:NO_PROXY = '127.0.0.1,localhost,::1'\n\
         $env:no_proxy = '127.0.0.1,localhost,::1'\n\
         $env:NODE_USE_ENV_PROXY = '1'\n\
         Write-Host '[agy-route] Account: {email_ps} | Proxy: {proxy_url}' -ForegroundColor Cyan\n\
         & '{agy_str}'{agy_args}"
    );
    let encoded = encode_powershell_utf16le(&ps_script);

    // 优先使用 Windows Terminal (`wt.exe`)，使用 -EncodedCommand 保证命令行不含任何分号，严格只开 1 个标签页
    let mut wt_cmd = Command::new("wt.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        wt_cmd.creation_flags(0x0800_0000);
    }
    let wt_res = wt_cmd
        .args([
            "new-tab",
            "--title",
            &title,
            "-d",
            &workdir,
            "powershell.exe",
            "-NoExit",
            "-EncodedCommand",
            &encoded,
        ])
        .spawn();

    if wt_res.is_ok() {
        return Ok(());
    }

    Command::new("powershell.exe")
        .current_dir(&workdir)
        .args(["-NoExit", "-EncodedCommand", &encoded])
        .spawn()
        .context("拉起 PowerShell 终端窗口失败")?;
    Ok(())
}

/// 在当前终端同步执行带专属代理环境的 `agy.exe`（用于 CLI 模式 `ag-switch use <号> [-c]`）。
pub fn exec_agy_inline(
    local_port: u16,
    extra_args: &[String],
    settings: &AppSettings,
) -> Result<i32> {
    let agy_exe = find_agy_executable(settings);
    let mut cmd = Command::new(&agy_exe);
    for (k, v) in proxy_env_pairs(local_port) {
        cmd.env(k, v);
    }
    cmd.args(extra_args);
    let status = cmd
        .status()
        .with_context(|| format!("执行 {} 失败", agy_exe.display()))?;
    Ok(status.code().unwrap_or(0))
}

/// 过滤 IDE 启动透传参数：只允许工作区目录/文件路径，严禁以 `-` 开头的 Electron/Chromium 危险标志（如 `--gpu-launcher`/`--proxy-server`）。
pub fn sanitize_ide_launch_args(extra_args: &[String]) -> Result<Vec<String>> {
    let mut safe = Vec::new();
    for raw in extra_args {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('-')
            || trimmed.contains('\0')
            || trimmed.contains('\r')
            || trimmed.contains('\n')
        {
            bail!("安全拦截：不允许向 IDE 启动透传标志或控制字符参数 ({trimmed})");
        }
        safe.push(trimmed.to_string());
    }
    Ok(safe)
}

/// 通过 Win32 `ShellExecuteW` 安全打开本地文件或 HTTP(S) URL，彻底规避 `cmd /C start` 的 `&`/`|`/`%` 命令注入。
pub fn shell_open_target(target: &str) -> Result<()> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.contains('\r') || trimmed.contains('\n')
    {
        bail!("无效的打开目标");
    }
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        const SW_SHOWNORMAL: i32 = 1;
        let op: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = OsStr::new(trimmed)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc <= 32 {
            bail!("ShellExecuteW 打开失败 (code={rc})");
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        bail!("仅支持 Windows 平台")
    }
}

/// 在浏览器中打开 URL（默认系统浏览器，严格白名单仅放行 `http://` / `https://`）。
pub fn open_url_in_browser(url: &str) -> Result<()> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        bail!("安全拦截：仅允许打开 http:// 或 https:// 链接");
    }
    shell_open_target(trimmed).context("打开系统浏览器失败")
}

/// Windows Job Object 子进程树守卫：将子进程纳入带 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的作业对象，
/// 确保显式终止、超时或父进程异常退出时 OS 级瞬间回收整棵进程树（含 `language_server.exe` 与孙子进程），
/// 杜绝孤儿进程或管道挂死。
pub struct ProcessTreeGuard {
    #[cfg(windows)]
    handle: isize,
}

impl ProcessTreeGuard {
    #[cfg(windows)]
    pub fn attach(child: &tokio::process::Child) -> Option<Self> {
        use std::ffi::c_void;
        use std::ptr;

        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

        #[repr(C)]
        #[derive(Default)]
        struct JobObjectBasicLimitInformation {
            per_process_user_time_limit: i64,
            per_job_user_time_limit: i64,
            limit_flags: u32,
            minimum_working_set_size: usize,
            maximum_working_set_size: usize,
            active_process_limit: u32,
            affinity: usize,
            priority_class: u32,
            scheduling_class: u32,
        }

        #[repr(C)]
        #[derive(Default)]
        struct IoCounters {
            read_operation_count: u64,
            write_operation_count: u64,
            other_operation_count: u64,
            read_transfer_count: u64,
            write_transfer_count: u64,
            other_transfer_count: u64,
        }

        #[repr(C)]
        #[derive(Default)]
        struct JobObjectExtendedLimitInformation {
            basic_limit_information: JobObjectBasicLimitInformation,
            io_info: IoCounters,
            process_memory_limit: usize,
            job_memory_limit: usize,
            peak_process_memory_used: usize,
            peak_job_memory_used: usize,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateJobObjectW(
                lp_job_attributes: *const c_void,
                lp_name: *const u16,
            ) -> isize;
            fn SetInformationJobObject(
                h_job: isize,
                job_object_info_class: u32,
                lp_job_object_info: *const c_void,
                cb_job_object_info_length: u32,
            ) -> i32;
            fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
            fn CloseHandle(h_object: isize) -> i32;
        }

        let proc_handle = child.raw_handle()? as isize;
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if job == 0 {
            return None;
        }
        let mut info = JobObjectExtendedLimitInformation::default();
        info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok_set = unsafe {
            SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                (&info as *const JobObjectExtendedLimitInformation) as *const c_void,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            )
        };
        if ok_set == 0 {
            unsafe {
                CloseHandle(job);
            }
            return None;
        }
        let ok_assign = unsafe { AssignProcessToJobObject(job, proc_handle) };
        if ok_assign == 0 {
            unsafe {
                CloseHandle(job);
            }
            return None;
        }
        Some(Self { handle: job })
    }

    #[cfg(not(windows))]
    pub fn attach(_child: &tokio::process::Child) -> Option<Self> {
        None
    }

    #[cfg(windows)]
    pub fn terminate(&self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn TerminateJobObject(h_job: isize, u_exit_code: u32) -> i32;
        }
        unsafe {
            let _ = TerminateJobObject(self.handle, 1);
        }
    }

    #[cfg(not(windows))]
    pub fn terminate(&self) {}
}

#[cfg(windows)]
impl Drop for ProcessTreeGuard {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CloseHandle(h_object: isize) -> i32;
        }
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_powershell_command_has_no_semicolons_for_wt_and_roundtrips() {
        let script = "$env:HTTP_PROXY = 'http://127.0.0.1:10901'; Write-Host 'ok'; & 'agy.exe'";
        let encoded = encode_powershell_utf16le(script);
        assert!(!encoded.contains(';'), "wt.exe splits on raw semicolons");
        assert!(!encoded.contains('"'));
        let raw = STANDARD.decode(&encoded).unwrap();
        assert_eq!(raw.len() % 2, 0);
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let decoded = String::from_utf16(&units).unwrap();
        assert_eq!(decoded, script);
    }

    #[test]
    fn sanitize_ide_launch_args_blocks_electron_flags_and_allows_paths() {
        let ok = sanitize_ide_launch_args(&[r"C:\Users\demo\project".into()]).unwrap();
        assert_eq!(ok, vec![r"C:\Users\demo\project"]);

        assert!(sanitize_ide_launch_args(&["--gpu-launcher=cmd /c calc".into()]).is_err());
        assert!(sanitize_ide_launch_args(&["--proxy-server=http://evil:8080".into()]).is_err());
        assert!(sanitize_ide_launch_args(&["-inspect".into()]).is_err());
        assert!(sanitize_ide_launch_args(&["C:\\ok\ncalc".into()]).is_err());
    }

    #[test]
    fn process_matchers_exclude_unrelated_apps_and_other_ide_lsp() {
        assert!(is_antigravity_app_image("antigravity.exe"));
        assert!(!is_antigravity_app_image("node.exe"));
        assert!(!is_antigravity_app_image("python.exe"));

        assert!(is_antigravity_ls_path(
            r"c:\users\demo\appdata\local\programs\antigravity\resources\app\extensions\language_server.exe"
        ));
        assert!(!is_antigravity_ls_path(
            r"c:\users\demo\appdata\local\programs\windsurf\resources\app\language_server.exe"
        ));
        assert!(!is_antigravity_ls_path(
            r"c:\tools\codeium\language_server_windows_x64.exe"
        ));
    }
}
