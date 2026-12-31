//! Gemini Bridge 本机服务、Cloudflare 隧道、Native Messaging `v1` 控制面与 Firefox/Camoufox 隔离扩展一体化托管模块。
//!
//! 设计要点：
//! 1. **零额外端口暴露**：直接复用 Gemini Bridge 官方本机状态目录与 `Native Messaging v1` 4 字节长度前缀帧协议，
//!    服务在线时支持零停机（不断 Quick Tunnel 临时域名）热增删工作区目录与查询配对/待审批状态，离线时无缝回退 CLI。
//! 2. **macOS `.app` GUI 环境自愈**：自动补齐 `~/.local/bin`、`/opt/homebrew/bin`、`/usr/local/bin` 到子进程 `PATH`，
//!    确保从访达/程序坞双击启动 `agy-route.app` 时依然能定位 `cloudflared` 与 `gemini-bridge`。
//! 3. **敏感令牌零泄漏**：Named Tunnel Token 仅通过进程环境变量 `TUNNEL_TOKEN` 传递，日志缓冲自动脱敏。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::core::models::{
    AppSettings, DEFAULT_GEMINI_BRIDGE_PORT, DEFAULT_GEMINI_BRIDGE_SSH_PORT,
    DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT, GeminiBridgeTunnelMode,
};

const MAX_LOG_LINES: usize = 80;
const GEMINI_BRIDGE_GIT_URL: &str = "https://github.com/Sword-New-New/Gemini-Bridge.git";
const EXPECTED_FIREFOX_ADDON_ID: &str = "gemini-bridge@geminibridge.local";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeminiBridgeWorkspaceItem {
    pub id: String,
    pub path: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GeminiBridgeSnapshot {
    pub cli_available: bool,
    pub cli_path: Option<String>,
    pub native_manifest_installed: bool,
    pub native_manifest_path: String,
    pub addon_available: bool,
    pub addon_dir: Option<String>,
    pub cloudflared_available: bool,
    pub cloudflared_path: Option<String>,
    #[serde(default)]
    pub ssh_available: bool,
    #[serde(default)]
    pub ssh_path: Option<String>,
    #[serde(default)]
    pub ssh_tunnel_running: bool,
    #[serde(default)]
    pub active_mode: GeminiBridgeTunnelMode,
    pub state_dir: String,
    pub service_running: bool,
    pub managed_by_agy_route: bool,
    pub active_port: Option<u16>,
    pub public_origin: Option<String>,
    pub mcp_endpoint: Option<String>,
    pub paired_connections: usize,
    pub pending_approvals: usize,
    #[serde(default)]
    pub pending_pairing_waiting_approve: usize,
    #[serde(default)]
    pub pending_pairing_waiting_continue: usize,
    pub workspaces: Vec<GeminiBridgeWorkspaceItem>,
    pub recent_logs: Vec<String>,
    pub last_error: Option<String>,
    /// 多账号接力持棒摘要（由守护进程填充；只含账号 ID 与连接尾号）
    #[serde(default)]
    pub relay: crate::core::bridge_relay::RelaySummary,
}

/// 公网 `/mcp` 端到端连通性自检报告（区分本机监听、TLS 证书与远端反代转发）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GeminiBridgeProbeReport {
    pub local_port: u16,
    pub local_port_ok: bool,
    pub local_detail: String,
    pub checked_url: String,
    pub public_ok: bool,
    pub public_status: Option<u16>,
    pub public_latency_ms: Option<u64>,
    pub public_detail: String,
    pub summary: String,
}

/// 纯本地生成的 VPS 反代只读参考模板（绝不自动修改用户远程服务器）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReverseProxyTemplates {
    pub host: String,
    pub caddy: String,
    pub nginx: String,
    pub ssh_cmd: String,
    pub frpc: String,
}

/// 解析 Gemini Bridge 官方本机状态目录（与 `gemini_bridge/settings.py:state_dir()` 严格一致）。
pub fn resolve_gemini_bridge_state_dir() -> PathBuf {
    if let Ok(val) = std::env::var("GEMINI_BRIDGE_STATE_DIR") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app).join("GeminiBridge");
        }
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("GeminiBridge")
    }
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("Library/Application Support/Gemini Bridge")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("gemini-bridge");
            }
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(".local/state/gemini-bridge")
    }
}

/// 解析 Firefox / Camoufox 读取的 `com.geminibridge.host.json` Native Messaging 清单路径。
pub fn expected_native_manifest_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("Library/Application Support/Mozilla/NativeMessagingHosts/com.geminibridge.host.json")
    }
    #[cfg(windows)]
    {
        resolve_gemini_bridge_state_dir().join("firefox-host.json")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(".mozilla/native-messaging-hosts/com.geminibridge.host.json")
    }
}

/// 探测本机已构建的 Gemini Bridge Firefox 未打包扩展目录（含 `manifest.json`）。
pub fn detect_firefox_addon_dir(agy_data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        agy_data_dir
            .join("gemini-bridge-repo")
            .join("dist")
            .join("firefox"),
    ];
    if let Some(home) = dirs::home_dir() {
        candidates.push(
            home.join("Tools")
                .join("Gemini-Bridge")
                .join("dist")
                .join("firefox"),
        );
        candidates.push(
            home.join("Code")
                .join("Gemini-Bridge")
                .join("dist")
                .join("firefox"),
        );
    }

    for dir in candidates {
        let mf = dir.join("manifest.json");
        if mf.is_file()
            && let Ok(raw) = std::fs::read_to_string(&mf)
            && raw.contains(EXPECTED_FIREFOX_ADDON_ID)
        {
            return Some(dir);
        }
    }
    None
}

/// 探测本机 `gemini-bridge` CLI 可执行文件。
pub fn detect_gemini_bridge_cli() -> Option<PathBuf> {
    let state = resolve_gemini_bridge_state_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        candidates.push(
            state
                .join("install")
                .join("venv")
                .join("Scripts")
                .join("gemini-bridge.exe"),
        );
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local").join("bin").join("gemini-bridge"));
        }
        candidates.push(
            state
                .join("install")
                .join("venv")
                .join("bin")
                .join("gemini-bridge"),
        );
    }
    if let Ok(path_env) = std::env::var("PATH") {
        let bin_name = if cfg!(windows) {
            "gemini-bridge.exe"
        } else {
            "gemini-bridge"
        };
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir.join(bin_name));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 从 Native Messaging 清单 JSON 文本中提取已注册的权威启动器 `"path"` 字段。
pub fn parse_native_manifest_launcher_path(raw_json: &str) -> Option<PathBuf> {
    let val: Value = serde_json::from_str(raw_json).ok()?;
    let raw_path = val.get("path").and_then(Value::as_str)?.trim();
    if raw_path.is_empty() {
        return None;
    }
    Some(PathBuf::from(raw_path))
}

/// 探测本机 Native Host 启动器可执行文件（优先读取已注册的 Native Messaging 清单权威 `path`）。
pub fn detect_native_host_launcher() -> Option<PathBuf> {
    let state = resolve_gemini_bridge_state_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mf_path = expected_native_manifest_path();
    if mf_path.is_file()
        && let Ok(raw) = std::fs::read_to_string(&mf_path)
        && let Some(from_manifest) = parse_native_manifest_launcher_path(&raw)
    {
        candidates.push(from_manifest);
    }
    #[cfg(windows)]
    {
        candidates.push(state.join("native-host.cmd"));
        candidates.push(
            state
                .join("install")
                .join("venv")
                .join("Scripts")
                .join("gemini-bridge-native-host.exe"),
        );
    }
    #[cfg(not(windows))]
    {
        candidates.push(state.join("native-host"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local").join("bin").join("gemini-bridge-native-host"));
        }
        candidates.push(
            state
                .join("install")
                .join("venv")
                .join("bin")
                .join("gemini-bridge-native-host"),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 探测本机 `cloudflared` 可执行文件。
pub fn detect_cloudflared(agy_data_dir: &Path) -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "cloudflared.exe"
    } else {
        "cloudflared"
    };
    let mut candidates: Vec<PathBuf> = vec![agy_data_dir.join("bin").join(bin_name)];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local").join("bin").join(bin_name));
    }
    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/opt/homebrew/bin/cloudflared"));
        candidates.push(PathBuf::from("/usr/local/bin/cloudflared"));
    }
    #[cfg(windows)]
    {
        candidates.push(
            resolve_gemini_bridge_state_dir()
                .join("install")
                .join("bin")
                .join("cloudflared.exe"),
        );
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir.join(bin_name));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 探测本机 macOS OpenSSH 客户端可执行文件（用于自定义反代模式下可选的 `ssh -N -R` 反向转发）。
pub fn detect_ssh_binary() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/usr/bin/ssh"),
        PathBuf::from("/usr/local/bin/ssh"),
        PathBuf::from("/opt/homebrew/bin/ssh"),
    ];
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir.join("ssh"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 规范化并校验公网 HTTPS Origin（自动去除尾部 `/mcp` 与斜杠，拒绝非 HTTPS、空白或本机回环地址）。
pub fn normalize_public_origin(raw: &str) -> Result<String> {
    let mut trimmed = raw.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        bail!("请先填写公网固定 HTTPS 域名（例如 https://mcp.example.com）");
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("公网域名格式无效：不应包含空格或换行");
    }
    if let Some(stripped) = trimmed.strip_suffix("/mcp") {
        trimmed = stripped.trim_end_matches('/').to_string();
    }
    if !trimmed.starts_with("https://") {
        bail!("公网域名必须以 https:// 开头（Google 云端只接受有效 HTTPS 域名）");
    }
    let after_scheme = &trimmed["https://".len()..];
    if after_scheme.is_empty()
        || after_scheme.contains('/')
        || after_scheme.contains('?')
        || after_scheme.contains('#')
    {
        bail!("请只填写协议与域名（如 https://mcp.example.com），不要附带多余路径或参数");
    }
    let host_part = after_scheme
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host_part.is_empty()
        || !host_part.contains('.')
        || host_part == "localhost"
        || host_part == "127.0.0.1"
        || host_part == "0.0.0.0"
    {
        bail!("请填写有效的公网域名（不能是 localhost 或本机回环地址）");
    }
    if host_part.parse::<std::net::Ipv4Addr>().is_ok() {
        bail!("Google 云端不支持裸 IP，请填写已绑定有效 HTTPS 证书的域名（如 https://mcp.example.com）");
    }
    Ok(trimmed)
}

/// 校验 SSH 反向隧道目标主机名（拒绝 `-` 前缀以防 OpenSSH 参数注入）。
pub fn validate_ssh_target(raw: &str) -> Result<String> {
    let target = raw.trim();
    if target.is_empty() {
        bail!("请填写 SSH 目标（例如 ~/.ssh/config 别名或 user@your-vps）");
    }
    if target.starts_with('-') {
        bail!("SSH 目标不能以 '-' 开头");
    }
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("SSH 目标不应包含空格或控制字符");
    }
    Ok(target.to_string())
}

/// 根据当前设置生成只读 VPS 反代参考配置（Caddy / Nginx / 手动 SSH 命令 / frpc）。
pub fn build_reverse_proxy_templates(settings: &AppSettings) -> ReverseProxyTemplates {
    let local_port = if (1024..=65535).contains(&settings.gemini_bridge_port) {
        settings.gemini_bridge_port
    } else {
        DEFAULT_GEMINI_BRIDGE_PORT
    };
    let remote_port = if (1024..=65535).contains(&settings.gemini_bridge_ssh_remote_port) {
        settings.gemini_bridge_ssh_remote_port
    } else {
        DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT
    };
    let ssh_port = if settings.gemini_bridge_ssh_port == 0 {
        DEFAULT_GEMINI_BRIDGE_SSH_PORT
    } else {
        settings.gemini_bridge_ssh_port
    };
    let host = normalize_public_origin(&settings.gemini_bridge_custom_origin)
        .ok()
        .and_then(|o| o.strip_prefix("https://").map(str::to_string))
        .unwrap_or_else(|| "mcp.example.com".to_string());
    let ssh_target = settings.gemini_bridge_ssh_target.trim();
    let ssh_target_display = if ssh_target.is_empty() {
        "user@your-vps".to_string()
    } else {
        ssh_target.to_string()
    };
    let port_flag = if ssh_port == 22 {
        String::new()
    } else {
        format!("-p {ssh_port} ")
    };
    let key_flag = {
        let k = settings.gemini_bridge_ssh_identity_file.trim();
        if k.is_empty() {
            String::new()
        } else {
            format!("-i \"{k}\" ")
        }
    };

    let caddy = format!(
        "# VPS 上写入 /etc/caddy/Caddyfile（Caddy 自动签发 Let's Encrypt HTTPS 证书）\n\
         {host} {{\n\
         \treverse_proxy 127.0.0.1:{remote_port} {{\n\
         \t\tflush_interval -1\n\
         \t}}\n\
         }}"
    );

    let nginx = format!(
        "# VPS 上 Nginx 反代片段（需先用 certbot/acme.sh 为 {host} 签发有效 TLS 证书）\n\
         server {{\n\
         \tlisten 443 ssl http2;\n\
         \tserver_name {host};\n\
         \tssl_certificate     /etc/letsencrypt/live/{host}/fullchain.pem;\n\
         \tssl_certificate_key /etc/letsencrypt/live/{host}/privkey.pem;\n\n\
         \tlocation / {{\n\
         \t\tproxy_pass http://127.0.0.1:{remote_port};\n\
         \t\tproxy_http_version 1.1;\n\
         \t\tproxy_buffering off;\n\
         \t\tproxy_set_header Host $host;\n\
         \t\tproxy_set_header X-Forwarded-Proto https;\n\
         \t\tproxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n\
         \t}}\n\
         }}"
    );

    let ssh_cmd = format!(
        "# 本机终端手动建立反向转发（仅绑定 VPS 127.0.0.1:{remote_port}，不暴露公网端口）\n\
         ssh -N -T -o ExitOnForwardFailure=yes -o ServerAliveInterval=30 {port_flag}{key_flag}-R 127.0.0.1:{remote_port}:127.0.0.1:{local_port} {ssh_target_display}"
    );

    let frpc = format!(
        "# 如已使用 frp，在 frpc.toml 新增一条 TCP 转发至 VPS 127.0.0.1:{remote_port}\n\
         [[proxies]]\n\
         name = \"gemini-bridge\"\n\
         type = \"tcp\"\n\
         localIP = \"127.0.0.1\"\n\
         localPort = {local_port}\n\
         remotePort = {remote_port}"
    );

    ReverseProxyTemplates {
        host,
        caddy,
        nginx,
        ssh_cmd,
        frpc,
    }
}

/// 端到端探测本机监听端口与公网 `/mcp`（TLS 证书 + 反代回源连通性）。
pub async fn probe_bridge_endpoint(
    settings: &AppSettings,
    live_origin: Option<&str>,
    proxy_url_opt: Option<&str>,
) -> GeminiBridgeProbeReport {
    let local_port = if (1024..=65535).contains(&settings.gemini_bridge_port) {
        settings.gemini_bridge_port
    } else {
        DEFAULT_GEMINI_BRIDGE_PORT
    };

    let local_port_ok = tokio::time::timeout(
        Duration::from_millis(800),
        tokio::net::TcpStream::connect(("127.0.0.1", local_port)),
    )
    .await
    .is_ok_and(|r| r.is_ok());
    let local_detail = if local_port_ok {
        format!("本机 127.0.0.1:{local_port} 已监听")
    } else {
        format!("本机 127.0.0.1:{local_port} 未监听（请先点击「启动服务」）")
    };

    let configured_origin = match settings.gemini_bridge_tunnel_mode {
        GeminiBridgeTunnelMode::CustomReverseProxy => {
            normalize_public_origin(&settings.gemini_bridge_custom_origin).ok()
        }
        GeminiBridgeTunnelMode::CloudflareNamed => {
            normalize_public_origin(&settings.gemini_bridge_named_origin).ok()
        }
        GeminiBridgeTunnelMode::CloudflareQuick => None,
    };
    let origin_opt = live_origin
        .and_then(|s| normalize_public_origin(s).ok())
        .or(configured_origin);

    let Some(origin) = origin_opt else {
        let summary = if local_port_ok {
            "本机端口在线，但尚未获取到公网 HTTPS 域名".to_string()
        } else {
            "服务尚未启动且未配置固定公网域名".to_string()
        };
        return GeminiBridgeProbeReport {
            local_port,
            local_port_ok,
            local_detail,
            checked_url: String::new(),
            public_ok: false,
            public_status: None,
            public_latency_ms: None,
            public_detail: "请先启动隧道或填写公网固定 HTTPS 域名后再检测".to_string(),
            summary,
        };
    };

    let well_known_url = format!("{origin}/.well-known/oauth-protected-resource");
    let mcp_url = format!("{origin}/mcp");

    let mut builder = reqwest::Client::builder()
        .user_agent("agy-route-probe/1.2")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(12));
    if settings.gemini_bridge_use_proxy_for_tunnel
        && let Some(raw_p) = proxy_url_opt.map(str::trim).filter(|s| !s.is_empty())
    {
        let url = if raw_p.contains("://") {
            raw_p.to_string()
        } else {
            format!("http://{raw_p}")
        };
        if let Ok(px) = reqwest::Proxy::all(&url) {
            builder = builder.proxy(px);
        }
    }

    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            return GeminiBridgeProbeReport {
                local_port,
                local_port_ok,
                local_detail,
                checked_url: mcp_url,
                public_ok: false,
                public_status: None,
                public_latency_ms: None,
                public_detail: format!("创建 HTTPS 探测客户端失败: {e}"),
                summary: "探测客户端初始化失败".to_string(),
            };
        }
    };

    let started = std::time::Instant::now();
    match client.get(&well_known_url).send().await {
        Ok(resp) => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            if status == 200
                && (body.contains("resource") || body.contains("authorization_servers"))
            {
                return GeminiBridgeProbeReport {
                    local_port,
                    local_port_ok,
                    local_detail,
                    checked_url: mcp_url,
                    public_ok: true,
                    public_status: Some(status),
                    public_latency_ms: Some(latency_ms),
                    public_detail: format!(
                        "HTTPS 证书有效，已收到 Gemini Bridge OAuth 元数据 ({latency_ms}ms)"
                    ),
                    summary: format!("端到端连通正常 ({latency_ms}ms)"),
                };
            }
            if matches!(status, 502 | 503 | 504) {
                return GeminiBridgeProbeReport {
                    local_port,
                    local_port_ok,
                    local_detail,
                    checked_url: mcp_url,
                    public_ok: false,
                    public_status: Some(status),
                    public_latency_ms: Some(latency_ms),
                    public_detail: format!(
                        "域名 HTTPS 可达，但反代回源失败 (HTTP {status})：请检查 SSH 反向隧道 / frp 是否在线，且 VPS 反代端口与转发端口一致"
                    ),
                    summary: format!("反代回源失败 (HTTP {status})"),
                };
            }
            let started2 = std::time::Instant::now();
            match client.get(&mcp_url).send().await {
                Ok(r2) => {
                    let ms2 = started2.elapsed().as_millis() as u64;
                    let s2 = r2.status().as_u16();
                    let has_auth_hdr = r2.headers().contains_key("www-authenticate");
                    let ok2 = matches!(s2, 200 | 401 | 405) && (has_auth_hdr || local_port_ok);
                    let detail2 = if ok2 {
                        format!("公网 /mcp 端点已响应 (HTTP {s2}, {ms2}ms)")
                    } else if matches!(s2, 502 | 503 | 504) {
                        format!("域名 HTTPS 可达，但反代无法连回本机 (HTTP {s2})")
                    } else {
                        format!(
                            "公网返回 HTTP {s2}（未检测到 Gemini Bridge 特征，请核对反代路径与域名）"
                        )
                    };
                    GeminiBridgeProbeReport {
                        local_port,
                        local_port_ok,
                        local_detail,
                        checked_url: mcp_url,
                        public_ok: ok2,
                        public_status: Some(s2),
                        public_latency_ms: Some(ms2),
                        public_detail: detail2,
                        summary: if ok2 {
                            format!("端到端连通正常 ({ms2}ms)")
                        } else {
                            format!("公网响应异常 (HTTP {s2})")
                        },
                    }
                }
                Err(e2) => GeminiBridgeProbeReport {
                    local_port,
                    local_port_ok,
                    local_detail,
                    checked_url: mcp_url,
                    public_ok: false,
                    public_status: Some(status),
                    public_latency_ms: Some(latency_ms),
                    public_detail: format!("探测 /mcp 失败: {e2}"),
                    summary: "公网探测失败".to_string(),
                },
            }
        }
        Err(e) => {
            let err_str = e.to_string();
            let err_lower = err_str.to_ascii_lowercase();
            let detail = if err_lower.contains("certificate")
                || err_lower.contains("tls")
                || err_lower.contains("ssl")
                || err_lower.contains("handshake")
            {
                format!(
                    "HTTPS 证书校验失败（Google 仅认正规 CA 证书，请检查 Caddy/Nginx 证书）: {err_str}"
                )
            } else if e.is_timeout() {
                format!(
                    "连接 {origin} 超时：请检查域名 DNS 解析、VPS 防火墙 443 端口或本机代理设置"
                )
            } else {
                format!("无法连接 {origin}: {err_str}")
            };
            GeminiBridgeProbeReport {
                local_port,
                local_port_ok,
                local_detail,
                checked_url: mcp_url,
                public_ok: false,
                public_status: None,
                public_latency_ms: None,
                public_detail: detail,
                summary: "公网域名不可达或证书异常".to_string(),
            }
        }
    }
}

/// 为子进程构造包含 `~/.local/bin`、`<agy_data_dir>/bin`、`/opt/homebrew/bin` 的完整 `PATH`。
pub fn build_enriched_path(agy_data_dir: &Path) -> String {
    let mut dirs_vec: Vec<PathBuf> = vec![agy_data_dir.join("bin")];
    if let Some(home) = dirs::home_dir() {
        dirs_vec.push(home.join(".local").join("bin"));
    }
    #[cfg(not(windows))]
    {
        dirs_vec.push(PathBuf::from("/opt/homebrew/bin"));
        dirs_vec.push(PathBuf::from("/usr/local/bin"));
    }
    if let Some(cf) = detect_cloudflared(agy_data_dir)
        && let Some(parent) = cf.parent()
    {
        dirs_vec.push(parent.to_path_buf());
    }
    if let Ok(existing) = std::env::var("PATH") {
        for p in std::env::split_paths(&existing) {
            if !dirs_vec.contains(&p) {
                dirs_vec.push(p);
            }
        }
    }
    std::env::join_paths(dirs_vec)
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 从任意日志文本中提取第一个 `https://<subdomain>.trycloudflare.com` Quick Tunnel Origin。
pub fn extract_quick_tunnel_origin(text: &str) -> Option<String> {
    let marker = "https://";
    let suffix = ".trycloudflare.com";
    let mut rest = text;
    while let Some(start) = rest.find(marker) {
        let after_scheme = &rest[start + marker.len()..];
        if let Some(end_host) = after_scheme.find(suffix) {
            let sub = &after_scheme[..end_host];
            if !sub.is_empty()
                && sub.len() <= 80
                && sub
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Some(format!("https://{sub}{suffix}"));
            }
        }
        rest = &rest[start + marker.len()..];
    }
    None
}

/// 组装公网 `/mcp` 完整接入地址。
pub fn format_mcp_endpoint(origin: &str) -> Option<String> {
    let trimmed = origin.trim().trim_end_matches('/');
    if trimmed.starts_with("https://") {
        Some(format!("{trimmed}/mcp"))
    } else {
        None
    }
}

/// 脱敏单行日志：遮蔽可能出现的长令牌（如 `--tunnel-token` 参数或 `TUNNEL_TOKEN`）。
pub fn redact_sensitive_log(line: &str, secret_token: &str) -> String {
    let mut out = line.trim_end().to_string();
    let tok = secret_token.trim();
    if !tok.is_empty() && tok.len() >= 8 && out.contains(tok) {
        out = out.replace(tok, "[REDACTED_TUNNEL_TOKEN]");
    }
    out
}

/// 编码 Native Messaging `v1` 4 字节本机字节序长度前缀帧。
pub fn encode_native_frame(payload: &Value) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(payload)?;
    if bytes.is_empty() || bytes.len() > 8192 {
        bail!("Native Messaging 请求体积超出允许范围 (1..=8192): {}", bytes.len());
    }
    let len = (bytes.len() as u32).to_ne_bytes();
    let mut frame = Vec::with_capacity(4 + bytes.len());
    frame.extend_from_slice(&len);
    frame.extend_from_slice(&bytes);
    Ok(frame)
}

/// 解码 Native Messaging `v1` 响应帧。
pub fn decode_native_frame(frame: &[u8]) -> Result<Value> {
    if frame.len() < 4 {
        bail!("Native Messaging 响应头不足 4 字节");
    }
    let mut hdr = [0u8; 4];
    hdr.copy_from_slice(&frame[..4]);
    let expected = u32::from_ne_bytes(hdr) as usize;
    if frame.len() < 4 + expected {
        bail!(
            "Native Messaging 响应截断: 期望 {} 字节，实际 {} 字节",
            expected,
            frame.len() - 4
        );
    }
    let val: Value = serde_json::from_slice(&frame[4..4 + expected])
        .context("解析 Native Messaging JSON 响应失败")?;
    Ok(val)
}

/// 通过本机 `native-host` 一次性发送 `v=1` 请求并读取响应（3 秒超时保护）。
pub async fn call_native_host_v1(request: Value) -> Result<Value> {
    let launcher = detect_native_host_launcher()
        .ok_or_else(|| anyhow!("未检测到 Gemini Bridge Native Host 启动器"))?;
    let frame = encode_native_frame(&request)?;

    let fut = async {
        let mut cmd = Command::new(&launcher);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 Native Host 失败: {}", launcher.display()))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&frame).await?;
            stdin.flush().await?;
            drop(stdin);
        }

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("无法获取 Native Host stdout"))?;
        let mut hdr = [0u8; 4];
        stdout
            .read_exact(&mut hdr)
            .await
            .context("读取 Native Host 4 字节长度头失败")?;
        let len = u32::from_ne_bytes(hdr) as usize;
        if len == 0 || len > 1024 * 1024 {
            bail!("Native Host 返回非法帧长度: {len}");
        }
        let mut body = vec![0u8; len];
        stdout
            .read_exact(&mut body)
            .await
            .context("读取 Native Host 帧负载失败")?;
        let _ = child.wait().await;

        let val: Value = serde_json::from_slice(&body)?;
        Ok::<Value, anyhow::Error>(val)
    };

    tokio::time::timeout(Duration::from_secs(3), fut)
        .await
        .context("请求 Gemini Bridge Native Host 超时 (3s)")?
}

/// 离线直接读取 `state_dir()/projects.json` 中的已登记工作区清单。
pub fn read_workspaces_from_disk(state_dir: &Path) -> Vec<GeminiBridgeWorkspaceItem> {
    let path = state_dir.join("projects.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_projects_json_str(&raw)
}

pub fn parse_projects_json_str(raw: &str) -> Vec<GeminiBridgeWorkspaceItem> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let default_id = val.get("default").and_then(Value::as_str).unwrap_or("");
    let mut items = Vec::new();
    if let Some(projects) = val.get("projects").and_then(Value::as_object) {
        for (id, entry) in projects {
            if let Some(root) = entry.get("root").and_then(Value::as_str) {
                items.push(GeminiBridgeWorkspaceItem {
                    id: id.clone(),
                    path: root.to_string(),
                    is_default: id == default_id,
                });
            }
        }
    }
    items.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.id.cmp(&b.id)));
    items
}

fn is_valid_pairing_ticket_token(token: &str) -> bool {
    let len = token.len();
    if len == 48 && token.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
        return true;
    }
    if len == 32
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return true;
    }
    false
}

/// 从用户输入（纯配对码、`/owner/<ticket>` 确认链接或 `gemini-bridge approve <ticket>` 整行命令）中提取合法单据码。
pub fn extract_pairing_ticket(raw_input: &str) -> Result<String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        bail!("请先粘贴隔离浏览器弹出的首次配对码或确认页链接");
    }
    if is_valid_pairing_ticket_token(trimmed) {
        return Ok(trimmed.to_string());
    }
    if let Some(idx) = trimmed.find("/owner/") {
        let after = &trimmed[idx + "/owner/".len()..];
        let seg = after
            .split(['?', '#', '/', ' ', '\t', '\r', '\n', '"', '\''])
            .next()
            .unwrap_or("");
        if is_valid_pairing_ticket_token(seg) {
            return Ok(seg.to_string());
        }
    }
    for part in trimmed.split(|c: char| {
        c.is_whitespace() || matches!(c, '/' | '?' | '&' | '=' | '#' | '"' | '\'' | '`')
    }) {
        if is_valid_pairing_ticket_token(part) {
            return Ok(part.to_string());
        }
    }
    bail!("未识别到有效的 32/48 位配对码，请从浏览器授权页复制「One-time request code」或完整确认页网址")
}

/// 只读统计 `owner.sqlite3` 中尚未过期的 OAuth 配对进度：
/// 返回 `(待本机批准配对码数, 本机已批准待网页点击 Continue 回跳换码数)`，零密钥读取。
pub fn inspect_owner_pairing_progress(state_dir: &Path) -> (usize, usize) {
    let db_path = state_dir.join("owner.sqlite3");
    if !db_path.is_file() {
        return (0, 0);
    }
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = rusqlite::Connection::open_with_flags(&db_path, flags) else {
        return (0, 0);
    };
    let _ = conn.busy_timeout(Duration::from_millis(400));
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mut waiting_approve = 0usize;
    let mut waiting_continue = 0usize;
    if let Ok(mut stmt) =
        conn.prepare("SELECT kind, data FROM records WHERE kind IN ('pending', 'code') AND expiry > ?1")
        && let Ok(rows) = stmt.query_map([now_secs], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
    {
        for row in rows.flatten() {
            let (kind, raw_data) = row;
            if kind == "code" {
                waiting_continue += 1;
            } else if kind == "pending"
                && let Ok(arr) = serde_json::from_str::<Value>(&raw_data)
            {
                let approved = arr
                    .as_array()
                    .and_then(|a| a.get(2))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if approved {
                    waiting_continue += 1;
                } else {
                    waiting_approve += 1;
                }
            }
        }
    }
    (waiting_approve, waiting_continue)
}

/// 批准浏览器端弹出的 Gemini 配对码（兼容纯配对码、确认页 URL 与 `gemini-bridge approve <code>`）。
pub async fn approve_pairing_code(agy_data_dir: &Path, raw_code: &str) -> Result<String> {
    let code = extract_pairing_ticket(raw_code)?;
    let cli = detect_gemini_bridge_cli()
        .ok_or_else(|| anyhow!("未安装 gemini-bridge 本机服务，请先点击一键安装/修复"))?;

    let mut cmd = Command::new(&cli);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("PATH", build_enriched_path(agy_data_dir))
        .arg("approve")
        .arg(&code)
        .stdin(Stdio::null());

    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .context("执行配对批准命令超时")?
        .with_context(|| format!("调用 {} approve 失败", cli.display()))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        bail!("批准配对码失败: {detail}");
    }
    Ok(
        "本机配对码已放行！请在 3 分钟内切回隔离浏览器的「Approved on this computer」标签页，点击「Continue to application」完成最后一步绑定"
            .to_string(),
    )
}

/// 在线（零停机 Native Messaging）或离线（CLI）自适应登记本地受控项目目录。
pub async fn add_bridge_workspace(
    agy_data_dir: &Path,
    folder_path: &Path,
    custom_name: Option<&str>,
    make_default: bool,
) -> Result<String> {
    let trimmed_str = folder_path.to_string_lossy().trim().to_string();
    if trimmed_str.is_empty() {
        bail!("项目目录路径不能为空");
    }
    let expanded = if let Some(rest) = trimmed_str.strip_prefix("~/") {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(rest)
    } else {
        PathBuf::from(&trimmed_str)
    };
    if !expanded.is_dir() {
        bail!("指定的本地项目目录不存在: {}", expanded.display());
    }
    let abs_dir = std::fs::canonicalize(&expanded).unwrap_or(expanded);
    let abs_str = abs_dir
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();

    // 1) 若服务在线，优先走 Native Host v1 热添加（不中断当前 Quick Tunnel 会话）
    let mut req = json!({
        "v": 1,
        "op": "projects.add",
        "path": abs_str,
        "makeDefault": make_default,
    });
    if let Some(name) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
        req["name"] = json!(name);
    }
    if let Ok(reply) = call_native_host_v1(req).await {
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(format!("已在线登记受控项目目录: {abs_str}"));
        }
        let err_code = reply
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("");
        if err_code != "unavailable" {
            let err_msg = reply
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Native Host 拒绝添加该目录");
            bail!("登记项目目录失败: {err_msg}");
        }
    }

    // 2) 服务离线：调用 CLI 写入 projects.json
    let cli = detect_gemini_bridge_cli()
        .ok_or_else(|| anyhow!("未安装 gemini-bridge 本机服务，请先点击一键安装/修复"))?;
    let mut cmd = Command::new(&cli);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("PATH", build_enriched_path(agy_data_dir))
        .arg("add")
        .arg("--replace");
    if make_default {
        cmd.arg("--default");
    }
    if let Some(name) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.arg("--name").arg(name);
    }
    cmd.arg(&abs_str).stdin(Stdio::null());

    let out = cmd.output().await.context("调用 gemini-bridge add 失败")?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("登记项目目录失败: {detail}");
    }
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(format!("已登记受控项目 [{id}] -> {abs_str}"))
}

/// 在线或离线自适应移除已登记的本地项目目录。
pub async fn remove_bridge_workspace(agy_data_dir: &Path, project_id: &str) -> Result<String> {
    let pid = project_id.trim();
    if pid.is_empty() {
        bail!("项目 ID 不能为空");
    }

    let req = json!({
        "v": 1,
        "op": "projects.remove",
        "projectId": pid,
    });
    if let Ok(reply) = call_native_host_v1(req).await {
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(format!("已在线移除项目授权: {pid}"));
        }
        let err_code = reply
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("");
        if err_code != "unavailable" {
            let err_msg = reply
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("移除失败");
            bail!("移除项目失败: {err_msg}");
        }
    }

    let cli = detect_gemini_bridge_cli()
        .ok_or_else(|| anyhow!("未安装 gemini-bridge 本机服务"))?;
    let mut cmd = Command::new(&cli);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("PATH", build_enriched_path(agy_data_dir))
        .arg("remove")
        .arg(pid)
        .stdin(Stdio::null());

    let out = cmd.output().await.context("调用 gemini-bridge remove 失败")?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("移除项目失败: {detail}");
    }
    Ok(format!("已移除受控项目: {pid}"))
}

/// 一键自动安装或修复缺失的 `Gemini-Bridge` 仓库/扩展构建/Native Host 注册（按需补齐 `cloudflared`）。
pub async fn install_or_repair_components(
    agy_data_dir: &Path,
    proxy_url_opt: Option<&str>,
    need_cloudflared: bool,
) -> Result<String> {
    std::fs::create_dir_all(agy_data_dir)?;
    let bin_dir = dirs::home_dir()
        .map(|h| h.join(".local").join("bin"))
        .unwrap_or_else(|| agy_data_dir.join("bin"));
    std::fs::create_dir_all(&bin_dir)?;

    // 1. 仅在 Cloudflare 模式下按需安装 cloudflared（自定义反代模式零依赖）
    if need_cloudflared && detect_cloudflared(agy_data_dir).is_none() {
        install_cloudflared_binary(&bin_dir, proxy_url_opt).await?;
    }

    // 2. 克隆或复用 ~/.agy-route/gemini-bridge-repo
    let repo_dir = agy_data_dir.join("gemini-bridge-repo");
    if !repo_dir.join("extension").join("build.mjs").is_file() {
        if repo_dir.exists() {
            let _ = std::fs::remove_dir_all(&repo_dir);
        }
        let mut git_cmd = Command::new("git");
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            git_cmd.creation_flags(CREATE_NO_WINDOW);
        }
        git_cmd
            .env("PATH", build_enriched_path(agy_data_dir))
            .args(["clone", "--depth", "1", GEMINI_BRIDGE_GIT_URL])
            .arg(&repo_dir)
            .stdin(Stdio::null());
        if let Some(p) = proxy_url_opt.map(str::trim).filter(|s| !s.is_empty()) {
            let full_p = if p.contains("://") {
                p.to_string()
            } else {
                format!("http://{p}")
            };
            git_cmd.env("HTTPS_PROXY", &full_p).env("HTTP_PROXY", &full_p);
        }
        let out = git_cmd
            .output()
            .await
            .context("调用 git clone 下载 Gemini-Bridge 失败")?;
        if !out.status.success() {
            bail!(
                "克隆 Gemini-Bridge 仓库失败: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }

    // 3. 构建 Firefox 未打包扩展并修补 strict_min_version -> "128.0"（兼容全系 Camoufox 135~159+）
    let mut node_cmd = Command::new("node");
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        node_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let node_out = node_cmd
        .current_dir(&repo_dir)
        .env("PATH", build_enriched_path(agy_data_dir))
        .args(["extension/build.mjs", "--target=firefox"])
        .stdin(Stdio::null())
        .output()
        .await
        .context("调用 node 构建 Gemini-Bridge Firefox 扩展失败（请确认已安装 Node.js）")?;
    if !node_out.status.success() {
        bail!(
            "构建 Firefox 扩展失败: {}",
            String::from_utf8_lossy(&node_out.stderr).trim()
        );
    }

    let mf_path = repo_dir.join("dist").join("firefox").join("manifest.json");
    if mf_path.is_file()
        && let Ok(raw) = std::fs::read_to_string(&mf_path)
        && let Ok(mut parsed) = serde_json::from_str::<Value>(&raw)
    {
        if let Some(gecko) = parsed
            .pointer_mut("/browser_specific_settings/gecko")
            .and_then(Value::as_object_mut)
        {
            gecko.insert("strict_min_version".into(), json!("128.0"));
            let _ = std::fs::write(&mf_path, serde_json::to_string_pretty(&parsed)? + "\n");
        }
    }

    // 4. 运行安装脚本注册本机 Python 服务与 Native Messaging Host
    #[cfg(not(windows))]
    {
        let mut sh_cmd = Command::new("bash");
        sh_cmd
            .current_dir(&repo_dir)
            .env("PATH", build_enriched_path(agy_data_dir))
            .arg("scripts/install.sh")
            .stdin(Stdio::null());
        if let Some(p) = proxy_url_opt.map(str::trim).filter(|s| !s.is_empty()) {
            let full_p = if p.contains("://") {
                p.to_string()
            } else {
                format!("http://{p}")
            };
            sh_cmd.env("HTTPS_PROXY", &full_p).env("HTTP_PROXY", &full_p);
        }
        let out = sh_cmd
            .output()
            .await
            .context("执行 scripts/install.sh 失败")?;
        if !out.status.success() {
            bail!(
                "安装 Gemini-Bridge 本机服务失败: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut ps_cmd = Command::new("powershell.exe");
        ps_cmd
            .creation_flags(CREATE_NO_WINDOW)
            .current_dir(&repo_dir)
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                r".\scripts\install.ps1",
            ])
            .stdin(Stdio::null());
        let out = ps_cmd
            .output()
            .await
            .context("执行 scripts/install.ps1 失败")?;
        if !out.status.success() {
            bail!(
                "安装 Gemini-Bridge Windows 服务失败: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }

    // 5. 应用 agy-route 多隔离窗口单 Profile 独立配对状态 & 待点 Continue 中间态补丁
    let _ = apply_agy_route_bridge_patches(agy_data_dir);

    // 6. 若当前尚未登记任何项目，自动初始化一个隔离沙盒测试目录
    let state_dir = resolve_gemini_bridge_state_dir();
    if read_workspaces_from_disk(&state_dir).is_empty()
        && let Some(home) = dirs::home_dir()
    {
        let sandbox = home.join("Code").join("gemini-bridge-sandbox");
        let _ = std::fs::create_dir_all(&sandbox);
        let readme = sandbox.join("README.md");
        if !readme.exists() {
            let _ = std::fs::write(
                &readme,
                "# Gemini Bridge 隔离测试沙盒\n\n由 `agy-route` 自动初始化的默认安全验证工作区。\n",
            );
        }
        let _ = add_bridge_workspace(agy_data_dir, &sandbox, Some("gemini-bridge-sandbox"), true).await;
    }

    Ok(if need_cloudflared {
        "Gemini Bridge 服务、Firefox 隔离扩展、Native Host 与 cloudflared 已全部就绪！".to_string()
    } else {
        "Gemini Bridge 服务、Firefox 隔离扩展与 Native Host 已就绪（自定义反代模式无需 cloudflared）！"
            .to_string()
    })
}

async fn install_cloudflared_binary(dest_dir: &Path, proxy_url_opt: Option<&str>) -> Result<PathBuf> {
    let mut builder = reqwest::Client::builder()
        .user_agent("agy-route/1.1")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300));
    if let Some(raw_p) = proxy_url_opt.map(str::trim).filter(|s| !s.is_empty()) {
        let url = if raw_p.contains("://") {
            raw_p.to_string()
        } else {
            format!("http://{raw_p}")
        };
        if let Ok(px) = reqwest::Proxy::all(&url) {
            builder = builder.proxy(px);
        }
    }
    let client = builder.build()?;

    #[cfg(target_os = "macos")]
    {
        let asset = if std::env::consts::ARCH == "aarch64" {
            "cloudflared-darwin-arm64.tgz"
        } else {
            "cloudflared-darwin-amd64.tgz"
        };
        let url = format!(
            "https://github.com/cloudflare/cloudflared/releases/latest/download/{asset}"
        );
        let bytes = client
            .get(&url)
            .send()
            .await
            .context("下载 cloudflared 官方压缩包失败")?
            .error_for_status()
            .context("下载 cloudflared 返回 HTTP 错误")?
            .bytes()
            .await?;
        let tmp_tgz = dest_dir.join("cloudflared-dl.tgz");
        std::fs::write(&tmp_tgz, &bytes)?;
        let status = Command::new("/usr/bin/tar")
            .arg("-xzf")
            .arg(&tmp_tgz)
            .arg("-C")
            .arg(dest_dir)
            .arg("cloudflared")
            .status()
            .await
            .context("解压 cloudflared.tgz 失败")?;
        let _ = std::fs::remove_file(&tmp_tgz);
        if !status.success() {
            bail!("tar 解压 cloudflared 返回非零退出码");
        }
        let target = dest_dir.join("cloudflared");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
        let _ = Command::new("/usr/bin/xattr")
            .arg("-cr")
            .arg(&target)
            .output()
            .await;
        return Ok(target);
    }

    #[cfg(windows)]
    {
        let url = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe";
        let bytes = client
            .get(url)
            .send()
            .await
            .context("下载 cloudflared.exe 失败")?
            .error_for_status()?
            .bytes()
            .await?;
        let target = dest_dir.join("cloudflared.exe");
        std::fs::write(&target, &bytes)?;
        return Ok(target);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = client;
        bail!("请先安装 cloudflared 到 PATH")
    }
}

struct SupervisorInner {
    child: Option<Child>,
    child_tree_guard: Option<crate::core::process::ProcessTreeGuard>,
    ssh_child: Option<Child>,
    ssh_tree_guard: Option<crate::core::process::ProcessTreeGuard>,
    active_mode: GeminiBridgeTunnelMode,
    active_port: Option<u16>,
    public_origin: Option<String>,
    logs: VecDeque<String>,
    last_error: Option<String>,
}

/// 由 `agy-route` 守护线程持有的 `gemini-bridge`（Cloudflare 隧道 / 自定义反代本地服务 + 可选本机 SSH 反向转发）托管器。
#[derive(Clone)]
pub struct GeminiBridgeSupervisor {
    inner: Arc<Mutex<SupervisorInner>>,
}

impl Default for GeminiBridgeSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl GeminiBridgeSupervisor {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(SupervisorInner {
                child: None,
                child_tree_guard: None,
                ssh_child: None,
                ssh_tree_guard: None,
                active_mode: GeminiBridgeTunnelMode::CloudflareQuick,
                active_port: None,
                public_origin: None,
                logs: VecDeque::with_capacity(MAX_LOG_LINES),
                last_error: None,
            })),
        }
    }

    fn push_log(inner: &mut SupervisorInner, line: String) {
        if line.is_empty() {
            return;
        }
        if inner.logs.len() >= MAX_LOG_LINES {
            inner.logs.pop_front();
        }
        inner.logs.push_back(line);
    }

    /// 启动（或重启）受管 Gemini Bridge 服务：
    /// - `CloudflareQuick`：`gemini-bridge tunnel`（随机 `*.trycloudflare.com`）
    /// - `CloudflareNamed`：`gemini-bridge tunnel --origin ... --tunnel-token ...`
    /// - `CustomReverseProxy`：`gemini-bridge serve --origin ...`（零 `cloudflared` 依赖）+ 可选纯客户端 `ssh -N -R` 转发
    pub async fn start(
        &self,
        agy_data_dir: &Path,
        settings: &AppSettings,
        tunnel_proxy_addr: Option<&str>,
    ) -> Result<String> {
        self.stop().await;

        let cli = detect_gemini_bridge_cli().ok_or_else(|| {
            anyhow!("未检测到 gemini-bridge 本机服务，请先点击「一键安装 / 修复组件」")
        })?;

        let mode = settings.gemini_bridge_tunnel_mode;
        let port = if (1024..=65535).contains(&settings.gemini_bridge_port) {
            settings.gemini_bridge_port
        } else {
            DEFAULT_GEMINI_BRIDGE_PORT
        };
        let wait_secs = settings.gemini_bridge_approval_wait_secs.min(45);

        let mut fixed_origin: Option<String> = None;
        let mut named_token = String::new();
        let mut ssh_cfg: Option<(PathBuf, String, u16, u16, Option<PathBuf>)> = None;

        match mode {
            GeminiBridgeTunnelMode::CloudflareQuick => {
                if detect_cloudflared(agy_data_dir).is_none() {
                    bail!("未检测到 cloudflared 隧道客户端，请先点击「一键安装 / 修复组件」");
                }
            }
            GeminiBridgeTunnelMode::CloudflareNamed => {
                if detect_cloudflared(agy_data_dir).is_none() {
                    bail!("未检测到 cloudflared 隧道客户端，请先点击「一键安装 / 修复组件」");
                }
                let origin = normalize_public_origin(&settings.gemini_bridge_named_origin)?;
                let tok = settings.gemini_bridge_tunnel_token.trim().to_string();
                if tok.is_empty() {
                    bail!("CF 固定域名模式需要填写 Cloudflare Tunnel Token");
                }
                fixed_origin = Some(origin);
                named_token = tok;
            }
            GeminiBridgeTunnelMode::CustomReverseProxy => {
                let origin = normalize_public_origin(&settings.gemini_bridge_custom_origin)?;
                fixed_origin = Some(origin);
                if settings.gemini_bridge_ssh_tunnel_enabled {
                    let ssh_bin = detect_ssh_binary().ok_or_else(|| {
                        anyhow!("未检测到本机 OpenSSH 客户端 (ssh)，请安装 OpenSSH 或关闭本机 SSH 隧道托管改用外部转发")
                    })?;
                    let target = validate_ssh_target(&settings.gemini_bridge_ssh_target)?;
                    let ssh_port = if settings.gemini_bridge_ssh_port == 0 {
                        DEFAULT_GEMINI_BRIDGE_SSH_PORT
                    } else {
                        settings.gemini_bridge_ssh_port
                    };
                    let remote_port =
                        if (1024..=65535).contains(&settings.gemini_bridge_ssh_remote_port) {
                            settings.gemini_bridge_ssh_remote_port
                        } else {
                            bail!("VPS 远端回环端口需在 1024~65535 范围内");
                        };
                    let key_opt = {
                        let raw_k = settings.gemini_bridge_ssh_identity_file.trim();
                        if raw_k.is_empty() {
                            None
                        } else {
                            let p = if let Some(rest) = raw_k.strip_prefix("~/") {
                                dirs::home_dir()
                                    .unwrap_or_else(|| PathBuf::from("."))
                                    .join(rest)
                            } else {
                                PathBuf::from(raw_k)
                            };
                            if !p.is_file() {
                                bail!("指定的 SSH 私钥文件不存在: {}", p.display());
                            }
                            Some(p)
                        }
                    };
                    ssh_cfg = Some((ssh_bin, target, ssh_port, remote_port, key_opt));
                }
            }
        }

        let mut cmd = Command::new(&cli);
        cmd.env("PATH", build_enriched_path(agy_data_dir))
            .env("PYTHONUNBUFFERED", "1");

        match mode {
            GeminiBridgeTunnelMode::CloudflareQuick => {
                cmd.arg("tunnel")
                    .arg("--port")
                    .arg(port.to_string())
                    .arg("--approval-wait")
                    .arg(wait_secs.to_string());
            }
            GeminiBridgeTunnelMode::CloudflareNamed => {
                cmd.arg("tunnel")
                    .arg("--port")
                    .arg(port.to_string())
                    .arg("--approval-wait")
                    .arg(wait_secs.to_string())
                    .arg("--origin")
                    .arg(fixed_origin.as_deref().unwrap_or_default())
                    .arg("--tunnel-token")
                    .arg(&named_token);
            }
            GeminiBridgeTunnelMode::CustomReverseProxy => {
                cmd.arg("serve")
                    .arg("--port")
                    .arg(port.to_string())
                    .arg("--approval-wait")
                    .arg(wait_secs.to_string())
                    .arg("--origin")
                    .arg(fixed_origin.as_deref().unwrap_or_default());
            }
        }

        if mode.requires_cloudflared()
            && settings.gemini_bridge_use_proxy_for_tunnel
            && let Some(raw_p) = tunnel_proxy_addr.map(str::trim).filter(|s| !s.is_empty())
        {
            let proxy_http = if raw_p.contains("://") {
                raw_p.to_string()
            } else {
                format!("http://{raw_p}")
            };
            cmd.env("HTTPS_PROXY", &proxy_http)
                .env("HTTP_PROXY", &proxy_http)
                .env("NO_PROXY", "127.0.0.1,localhost,::1")
                .env("no_proxy", "127.0.0.1,localhost,::1");
        } else {
            // 显式清理可能继承自宿主终端的损坏代理环境变量，保障出站干净
            for k in [
                "HTTPS_PROXY",
                "HTTP_PROXY",
                "ALL_PROXY",
                "https_proxy",
                "http_proxy",
                "all_proxy",
            ] {
                cmd.env_remove(k);
            }
        }

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "启动 {} {} 失败",
                cli.display(),
                if mode.requires_cloudflared() {
                    "tunnel"
                } else {
                    "serve"
                }
            )
        })?;
        let child_tree_guard = crate::core::process::ProcessTreeGuard::attach(&child);

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        {
            let mut guard = self.inner.lock().await;
            guard.logs.clear();
            guard.last_error = None;
            guard.active_mode = mode;
            guard.active_port = Some(port);
            guard.public_origin = fixed_origin.clone();
            let start_banner = match mode {
                GeminiBridgeTunnelMode::CloudflareQuick => format!(
                    "[agy-route] 正在启动 Cloudflare 临时隧道 (127.0.0.1:{port}, 审批等待 {wait_secs}s)..."
                ),
                GeminiBridgeTunnelMode::CloudflareNamed => format!(
                    "[agy-route] 正在启动 Cloudflare 固定域名隧道 ({} -> 127.0.0.1:{port}, 审批等待 {wait_secs}s)...",
                    fixed_origin.as_deref().unwrap_or("-")
                ),
                GeminiBridgeTunnelMode::CustomReverseProxy => format!(
                    "[agy-route] 正在启动自定义反代本地服务 (127.0.0.1:{port}, Origin={}, 审批等待 {wait_secs}s)...",
                    fixed_origin.as_deref().unwrap_or("-")
                ),
            };
            Self::push_log(&mut guard, start_banner);
            guard.child = Some(child);
            guard.child_tree_guard = child_tree_guard;
        }

        if let Some(out) = stdout {
            let inner_clone = self.inner.clone();
            let tok_clone = named_token.clone();
            let parse_quick = mode == GeminiBridgeTunnelMode::CloudflareQuick;
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = redact_sensitive_log(&line, &tok_clone);
                    let found_origin = if parse_quick {
                        extract_quick_tunnel_origin(&clean)
                    } else {
                        None
                    };
                    let mut g = inner_clone.lock().await;
                    if let Some(orig) = found_origin {
                        g.public_origin = Some(orig);
                    }
                    Self::push_log(&mut g, clean);
                }
            });
        }

        let mut stderr_task = stderr.map(|err| {
            let inner_clone = self.inner.clone();
            let tok_clone = named_token;
            let parse_quick = mode == GeminiBridgeTunnelMode::CloudflareQuick;
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = redact_sensitive_log(&line, &tok_clone);
                    let found_origin = if parse_quick {
                        extract_quick_tunnel_origin(&clean)
                    } else {
                        None
                    };
                    let mut g = inner_clone.lock().await;
                    if let Some(orig) = found_origin {
                        g.public_origin = Some(orig);
                    }
                    if clean.to_ascii_lowercase().contains("error")
                        || clean.starts_with("gemini-bridge:")
                    {
                        g.last_error = Some(clean.clone());
                    }
                    Self::push_log(&mut g, clean);
                }
            })
        });

        if mode == GeminiBridgeTunnelMode::CustomReverseProxy {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
            let mut local_ready = false;
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let exited_status = {
                    let mut g = self.inner.lock().await;
                    if let Some(ref mut ch) = g.child
                        && let Ok(Some(status)) = ch.try_wait()
                    {
                        Some(status)
                    } else {
                        None
                    }
                };
                if let Some(status) = exited_status {
                    if let Some(handle) = stderr_task.take() {
                        let _ = tokio::time::timeout(Duration::from_millis(250), handle).await;
                    }
                    let mut g = self.inner.lock().await;
                    let err_tail = g
                        .last_error
                        .clone()
                        .or_else(|| g.logs.back().cloned())
                        .unwrap_or_else(|| format!("进程提前退出 ({status})"));
                    g.child = None;
                    g.child_tree_guard = None;
                    g.active_port = None;
                    g.public_origin = None;
                    g.last_error = Some(err_tail.clone());
                    bail!("Gemini Bridge 本地服务启动失败: {err_tail}");
                }
                if tokio::time::timeout(
                    Duration::from_millis(200),
                    tokio::net::TcpStream::connect(("127.0.0.1", port)),
                )
                .await
                .is_ok_and(|r| r.is_ok())
                {
                    local_ready = true;
                    break;
                }
                if tokio::time::Instant::now() >= deadline {
                    break;
                }
            }

            if let Some((ssh_bin, target, ssh_port, remote_port, key_opt)) = ssh_cfg {
                let mut scmd = Command::new(&ssh_bin);
                scmd.args([
                    "-N",
                    "-T",
                    "-o",
                    "ExitOnForwardFailure=yes",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ServerAliveInterval=30",
                    "-o",
                    "ServerAliveCountMax=3",
                    "-o",
                    "ConnectTimeout=10",
                ])
                .arg("-p")
                .arg(ssh_port.to_string());
                if let Some(key_path) = key_opt {
                    scmd.arg("-i").arg(key_path);
                }
                scmd.arg("-R")
                    .arg(format!("127.0.0.1:{remote_port}:127.0.0.1:{port}"))
                    .arg("--")
                    .arg(&target)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                #[cfg(unix)]
                scmd.process_group(0);

                let mut ssh_child = match scmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        self.stop().await;
                        bail!("启动本机 SSH 反向隧道失败: {e}");
                    }
                };
                let ssh_tree_guard = crate::core::process::ProcessTreeGuard::attach(&ssh_child);
                let s_out = ssh_child.stdout.take();
                let s_err = ssh_child.stderr.take();
                {
                    let mut g = self.inner.lock().await;
                    Self::push_log(
                        &mut g,
                        format!(
                            "[ssh] 正在建立纯客户端反向转发 {target}:{ssh_port} (VPS 127.0.0.1:{remote_port} -> 本机 127.0.0.1:{port})..."
                        ),
                    );
                    g.ssh_child = Some(ssh_child);
                    g.ssh_tree_guard = ssh_tree_guard;
                }
                if let Some(out) = s_out {
                    let inner_clone = self.inner.clone();
                    tokio::spawn(async move {
                        let mut lines = BufReader::new(out).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            let clean = line.trim_end();
                            if !clean.is_empty() {
                                let mut g = inner_clone.lock().await;
                                Self::push_log(&mut g, format!("[ssh] {clean}"));
                            }
                        }
                    });
                }
                if let Some(err) = s_err {
                    let inner_clone = self.inner.clone();
                    tokio::spawn(async move {
                        let mut lines = BufReader::new(err).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            let clean = line.trim_end();
                            if !clean.is_empty() {
                                let mut g = inner_clone.lock().await;
                                g.last_error = Some(format!("[ssh] {clean}"));
                                Self::push_log(&mut g, format!("[ssh] {clean}"));
                            }
                        }
                    });
                }

                let ssh_deadline = tokio::time::Instant::now() + Duration::from_millis(1500);
                while tokio::time::Instant::now() < ssh_deadline {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    let exited = {
                        let mut g = self.inner.lock().await;
                        if let Some(ref mut sc) = g.ssh_child
                            && let Ok(Some(st)) = sc.try_wait()
                        {
                            let detail = g
                                .last_error
                                .clone()
                                .or_else(|| g.logs.back().cloned())
                                .unwrap_or_else(|| format!("SSH 退出 ({st})"));
                            g.ssh_child = None;
                            g.ssh_tree_guard = None;
                            Some(detail)
                        } else {
                            None
                        }
                    };
                    if let Some(detail) = exited {
                        self.stop().await;
                        bail!(
                            "本机 SSH 反向隧道连接失败（请确认已配置免密公钥且远端端口 127.0.0.1:{remote_port} 未被占用）: {detail}"
                        );
                    }
                }
                let mcp = format!("{}/mcp", fixed_origin.as_deref().unwrap_or(""));
                return Ok(format!(
                    "本地 MCP 服务 (:{} {}) 与 SSH 反向转发已就绪，公网地址: {mcp}",
                    port,
                    if local_ready { "已监听" } else { "启动中" }
                ));
            }

            let mcp = format!("{}/mcp", fixed_origin.as_deref().unwrap_or(""));
            return Ok(if local_ready {
                format!("本地 MCP 服务已就绪 (127.0.0.1:{port})，请通过自建反代访问: {mcp}")
            } else {
                format!("本地 MCP 服务正在后台启动 (127.0.0.1:{port})，固定地址: {mcp}")
            });
        }

        // CloudflareQuick / CloudflareNamed：等待最多 25 秒让本地监听与公网 Origin 就绪
        let deadline = tokio::time::Instant::now() + Duration::from_secs(25);
        loop {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let (exited_status, origin_opt) = {
                let mut g = self.inner.lock().await;
                if let Some(ref mut ch) = g.child
                    && let Ok(Some(status)) = ch.try_wait()
                {
                    (Some(status), None)
                } else {
                    (None, g.public_origin.clone())
                }
            };
            if let Some(status) = exited_status {
                // 等待 stderr 读取协程把最后一行完整报错写入缓冲，防止子进程极速退出时漏截尾行
                if let Some(handle) = stderr_task.take() {
                    let _ = tokio::time::timeout(Duration::from_millis(250), handle).await;
                }
                let mut g = self.inner.lock().await;
                let err_tail = g
                    .last_error
                    .clone()
                    .or_else(|| g.logs.back().cloned())
                    .unwrap_or_else(|| format!("进程提前退出 ({status})"));
                g.child = None;
                g.child_tree_guard = None;
                g.active_port = None;
                g.public_origin = None;
                g.last_error = Some(err_tail.clone());
                bail!("Gemini Bridge 隧道启动失败: {err_tail}");
            }
            if let Some(origin) = origin_opt {
                let ready = if mode == GeminiBridgeTunnelMode::CloudflareNamed {
                    tokio::time::timeout(
                        Duration::from_millis(180),
                        tokio::net::TcpStream::connect(("127.0.0.1", port)),
                    )
                    .await
                    .is_ok_and(|r| r.is_ok())
                } else {
                    true
                };
                if ready {
                    let mut g = self.inner.lock().await;
                    g.last_error = None;
                    let mcp = format!("{origin}/mcp");
                    return Ok(format!("Gemini Bridge 隧道已就绪: {mcp}"));
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(format!(
                    "Gemini Bridge 已在后台启动 (127.0.0.1:{port})，正在等待隧道连接就绪…"
                ));
            }
        }
    }

    /// 优雅停止受管服务（同步回收 `gemini-bridge` / `cloudflared` 与本机 SSH 反向转发整棵子进程树）。
    pub async fn stop(&self) {
        let (child_opt, child_guard_opt, ssh_opt, ssh_guard_opt) = {
            let mut g = self.inner.lock().await;
            g.active_port = None;
            g.public_origin = None;
            (
                g.child.take(),
                g.child_tree_guard.take(),
                g.ssh_child.take(),
                g.ssh_tree_guard.take(),
            )
        };
        if let Some(mut ssh_ch) = ssh_opt {
            #[cfg(unix)]
            if let Some(pid) = ssh_ch.id() {
                unsafe {
                    libc_sigterm(-(pid as i32));
                }
                let _ = tokio::time::timeout(Duration::from_secs(2), ssh_ch.wait()).await;
            }
            if let Some(guard) = ssh_guard_opt {
                guard.terminate();
            }
            let _ = ssh_ch.kill().await;
            let _ = ssh_ch.wait().await;
            let mut g = self.inner.lock().await;
            Self::push_log(&mut g, "[ssh] 本机 SSH 反向转发已停止".into());
        } else {
            drop(ssh_guard_opt);
        }
        if let Some(mut child) = child_opt {
            #[cfg(unix)]
            let mut exited_gracefully = false;
            #[cfg(unix)]
            if let Some(pid) = child.id() {
                // 向独立进程组（-pgid）广播 SIGTERM，让 gemini-bridge 与派生的 cloudflared 同步优雅退出
                unsafe {
                    libc_sigterm(-(pid as i32));
                }
                if tokio::time::timeout(Duration::from_secs(4), child.wait())
                    .await
                    .is_ok()
                {
                    exited_gracefully = true;
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
            }
            if let Some(guard) = child_guard_opt {
                guard.terminate();
            }
            #[cfg(unix)]
            if !exited_gracefully {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
            let mut g = self.inner.lock().await;
            Self::push_log(&mut g, "[agy-route] Gemini Bridge 服务已停止".into());
        } else {
            drop(child_guard_opt);
        }
    }

    /// 采集四大组件安装状态 + 实时在线服务状态 + 工作区目录清单。
    pub async fn snapshot(&self, agy_data_dir: &Path) -> GeminiBridgeSnapshot {
        let state_dir = resolve_gemini_bridge_state_dir();
        let cli = detect_gemini_bridge_cli();
        let mf_path = expected_native_manifest_path();
        let addon = detect_firefox_addon_dir(agy_data_dir);
        let cf = detect_cloudflared(agy_data_dir);
        let ssh_bin = detect_ssh_binary();

        let (
            managed_alive,
            ssh_alive,
            active_mode,
            mut active_port,
            mut public_origin,
            recent_logs,
            last_error,
        ) = {
            let mut g = self.inner.lock().await;
            let mut alive = false;
            if let Some(ref mut ch) = g.child {
                match ch.try_wait() {
                    Ok(Some(code)) => {
                        let msg = format!("[agy-route] 服务进程已退出 ({code})");
                        Self::push_log(&mut g, msg);
                        g.child = None;
                        g.child_tree_guard = None;
                        g.active_port = None;
                        g.public_origin = None;
                    }
                    Ok(None) => alive = true,
                    Err(_) => {
                        g.child = None;
                        g.child_tree_guard = None;
                    }
                }
            }
            let mut s_alive = false;
            if let Some(ref mut sc) = g.ssh_child {
                match sc.try_wait() {
                    Ok(Some(code)) => {
                        let msg = format!("[ssh] 本机 SSH 反向转发已退出 ({code})");
                        Self::push_log(&mut g, msg);
                        g.ssh_child = None;
                        g.ssh_tree_guard = None;
                    }
                    Ok(None) => s_alive = true,
                    Err(_) => {
                        g.ssh_child = None;
                        g.ssh_tree_guard = None;
                    }
                }
            }
            (
                alive,
                s_alive,
                g.active_mode,
                g.active_port,
                g.public_origin.clone(),
                g.logs.iter().cloned().collect::<Vec<_>>(),
                g.last_error.clone(),
            )
        };

        let mut service_running = managed_alive;
        let mut paired_connections = 0usize;
        let mut pending_approvals = 0usize;
        let mut workspaces = Vec::new();

        // 若 Native Host 已安装，调一次轻量 `dashboard.get` 读取权威运行态（兼容外部终端启动的实例）
        if cli.is_some()
            && let Ok(reply) = call_native_host_v1(json!({ "v": 1, "op": "dashboard.get" })).await
            && reply.get("ok").and_then(Value::as_bool) == Some(true)
            && let Some(data) = reply.get("data")
        {
            if data
                .pointer("/service/state")
                .and_then(Value::as_str)
                .is_some_and(|s| s == "ready")
            {
                service_running = true;
                if let Some(p) = data.pointer("/service/port").and_then(Value::as_u64) {
                    active_port = Some(p as u16);
                }
                if let Some(orig) = data
                    .pointer("/service/origin")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    public_origin = Some(orig.to_string());
                }
            }
            paired_connections = data
                .get("connections")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            pending_approvals = data
                .get("pendingCount")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;

            if let Some(projs) = data.get("projects").and_then(Value::as_array) {
                for item in projs {
                    if let (Some(id), Some(p)) = (
                        item.get("id").and_then(Value::as_str),
                        item.get("path").and_then(Value::as_str),
                    ) {
                        workspaces.push(GeminiBridgeWorkspaceItem {
                            id: id.to_string(),
                            path: p.to_string(),
                            is_default: item
                                .get("isDefault")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        });
                    }
                }
            }
        }

        if workspaces.is_empty() {
            workspaces = read_workspaces_from_disk(&state_dir);
        }

        let (pending_pairing_waiting_approve, pending_pairing_waiting_continue) =
            inspect_owner_pairing_progress(&state_dir);
        let mcp_endpoint = public_origin.as_deref().and_then(format_mcp_endpoint);

        GeminiBridgeSnapshot {
            cli_available: cli.is_some(),
            cli_path: cli.map(|p| p.display().to_string()),
            native_manifest_installed: mf_path.is_file(),
            native_manifest_path: mf_path.display().to_string(),
            addon_available: addon.is_some(),
            addon_dir: addon.map(|p| p.display().to_string()),
            cloudflared_available: cf.is_some(),
            cloudflared_path: cf.map(|p| p.display().to_string()),
            ssh_available: ssh_bin.is_some(),
            ssh_path: ssh_bin.map(|p| p.display().to_string()),
            ssh_tunnel_running: ssh_alive,
            active_mode,
            state_dir: state_dir.display().to_string(),
            service_running,
            managed_by_agy_route: managed_alive,
            active_port,
            public_origin,
            mcp_endpoint,
            paired_connections,
            pending_approvals,
            pending_pairing_waiting_approve,
            pending_pairing_waiting_continue,
            workspaces,
            recent_logs,
            last_error,
            relay: Default::default(),
        }
    }
}

#[cfg(unix)]
unsafe fn libc_sigterm(pid: i32) {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGTERM: i32 = 15;
    let _ = unsafe { kill(pid, SIGTERM) };
}

const NATIVE_HOST_PATCH_MARKER: &str = "# agy-route-pending-pairings-patch-v1";
const OVERLAY_JS_PATCH_MARKER: &str = "/* agy-route-multi-profile-patch-v1 */";

/// 幂等修补 `native_host.py`，在 `dashboard.get` 返回负载中追加只读 `pendingPairings` 进度计数。
pub fn patch_native_host_py_source(src: &str) -> Result<String> {
    if src.contains(NATIVE_HOST_PATCH_MARKER) {
        return Ok(src.to_string());
    }
    let anchor = "    return {\n        \"service\": {\"state\": \"ready\" if instance else \"offline\", **service},";
    if !src.contains(anchor) {
        bail!("native_host.py 未找到预期的 dashboard 返回锚点");
    }
    let helper_and_return = r#"    # agy-route-pending-pairings-patch-v1
    pending_pairings = {"waitingApprove": 0, "waitingContinue": 0}
    try:
        owner_db = directory / "owner.sqlite3"
        if owner_db.is_file():
            import time as _agy_time
            with sqlite3.connect(f"file:{owner_db}?mode=ro", uri=True, timeout=0.4) as _odb:
                for _kind, _raw in _odb.execute(
                    "SELECT kind, data FROM records WHERE kind IN ('pending', 'code') AND expiry > ?",
                    (int(_agy_time.time()),),
                ):
                    if _kind == "code":
                        pending_pairings["waitingContinue"] += 1
                    else:
                        _arr = json.loads(_raw)
                        if isinstance(_arr, list) and len(_arr) >= 3 and bool(_arr[2]):
                            pending_pairings["waitingContinue"] += 1
                        else:
                            pending_pairings["waitingApprove"] += 1
    except Exception:
        pass
    return {
        "pendingPairings": pending_pairings,
        "service": {"state": "ready" if instance else "offline", **service},"#;
    Ok(src.replacen(anchor, helper_and_return, 1))
}

/// 幂等修补 Firefox 扩展 `bridge_overlay.js`：
/// 1. 基于各隔离 Camoufox Profile 独立的 `localStorage` 按当前隧道 `origin` 独立维护配对状态，杜绝跨账号窗口状态混淆；
/// 2. 感知 `pendingPairings.waitingContinue` 中间态，在灵动岛胶囊与引导卡片显著区分「未验证配对码」与「已放行待点 Continue」；
/// 3. 在已配对态「权限设置」抽屉顶栏保留一键打开配对/复制 `/mcp` 地址快捷按钮，并在 `@` 菜单缺失连接器时自动回退未配对提示。
pub fn patch_firefox_overlay_js_source(src: &str) -> Result<String> {
    if src.contains(OVERLAY_JS_PATCH_MARKER) {
        return Ok(src.to_string());
    }
    let mut out = src.to_string();

    let fn_anchor = "  function effectiveConnectorName() {";
    if !out.contains(fn_anchor) {
        bail!("bridge_overlay.js 未找到 effectiveConnectorName 锚点");
    }
    let helper_block = r#"  /* agy-route-multi-profile-patch-v1 */
  const AGY_PAIRED_ORIGIN_KEY = "agy_route_gb_paired_origin";
  function getProfilePairedOrigin() {
    try {
      return localStorage.getItem(AGY_PAIRED_ORIGIN_KEY) || "";
    } catch {
      return "";
    }
  }
  function markProfilePairedForCurrentOrigin(dash = state.dashboard) {
    const orig = String(dash?.service?.origin || "").trim();
    if (!orig) return;
    try {
      localStorage.setItem(AGY_PAIRED_ORIGIN_KEY, orig);
    } catch {}
  }
  function clearProfilePairedOrigin() {
    try {
      localStorage.removeItem(AGY_PAIRED_ORIGIN_KEY);
    } catch {}
  }
  function isProfileNeedsPair(dash = state.dashboard) {
    if (!dash || dash?.enforcement !== "active") return false;
    if ((dash?.connections?.length ?? 0) === 0) return true;
    if (typeof isConnectorActiveNow === "function" && isConnectorActiveNow()) {
      markProfilePairedForCurrentOrigin(dash);
      return false;
    }
    const curOrig = String(dash?.service?.origin || "").trim();
    if (!curOrig) return false;
    return getProfilePairedOrigin() !== curOrig;
  }
  function agyPendingPairingHint(dash = state.dashboard, isBar = false) {
    const wc = dash?.pendingPairings?.waitingContinue ?? 0;
    const wa = dash?.pendingPairings?.waitingApprove ?? 0;
    const isZh = /^zh/i.test(String(state.lang || globalThis.navigator?.language || ""));
    if (wc > 0) {
      return isBar
        ? (isZh ? "待点 Continue 完成绑定" : "Click Continue in Auth Tab")
        : (isZh
            ? "✓ 配对码已放行！请切回「Approved on this computer」标签页点击 Continue to application，再点右侧重新检测"
            : "✓ Code approved! Switch to the \"Approved on this computer\" tab, click \"Continue to application\", then click Recheck.");
    }
    if (wa > 0) {
      return isBar
        ? null
        : (isZh
            ? "状态：已生成网页配对码，请复制到 agy-route 点击「批准网页配对码」"
            : "Status: Pairing code generated — approve it in agy-route first");
    }
    if (!isBar && (dash?.connections?.length ?? 0) > 0) {
      return isZh
        ? "状态：本机服务在线（当前隔离窗口尚未确认配对；若当前账号已绑定 MCP，请点右侧重新检测）"
        : "Status: Local service online (this isolated profile is unpaired; click Recheck if already linked)";
    }
    return null;
  }

  function effectiveConnectorName() {"#;
    out = out.replacen(fn_anchor, helper_block, 1);

    let err_anchor = "        state.connectorPicker = {\n          candidates: [],\n          draft: effectiveConnectorName(),\n          error: tr(\"overlay.errConnNotInMenu\", { name: targetName }),\n        };";
    if out.contains(err_anchor) {
        let err_rep = "        clearProfilePairedOrigin();\n        state.connectorPicker = {\n          candidates: [],\n          draft: effectiveConnectorName(),\n          error: tr(\"overlay.errConnNotInMenu\", { name: targetName }),\n        };";
        out = out.replacen(err_anchor, err_rep, 1);
    }

    let setup_needs_anchor = "    const needsPair = svcReady && dash?.enforcement === \"active\" && (dash?.connections?.length ?? 0) === 0;";
    if !out.contains(setup_needs_anchor) {
        bail!("bridge_overlay.js 未找到 renderSetupGuideContent needsPair 锚点");
    }
    out = out.replacen(
        setup_needs_anchor,
        "    const needsPair = svcReady && isProfileNeedsPair(dash);",
        1,
    );

    let hint_anchor = "      statusHint = hasPublicOrigin\n        ? tr(\"overlay.setupReadyStatus\")\n        : tr(\"overlay.setupLocalOnlyStatus\");";
    if out.contains(hint_anchor) {
        out = out.replacen(
            hint_anchor,
            "      statusHint = hasPublicOrigin\n        ? (agyPendingPairingHint(dash, false) || tr(\"overlay.setupReadyStatus\"))\n        : tr(\"overlay.setupLocalOnlyStatus\");",
            1,
        );
    }

    let retry_anchor = "    retryBtn.addEventListener(\"click\", () => refreshAll(true, false));";
    if out.contains(retry_anchor) {
        out = out.replacen(
            retry_anchor,
            "    retryBtn.addEventListener(\"click\", async () => {\n      await refreshAll(true, false);\n      if ((state.dashboard?.connections?.length ?? 0) > 0 && (state.dashboard?.pendingPairings?.waitingContinue ?? 0) === 0) {\n        markProfilePairedForCurrentOrigin(state.dashboard);\n        renderAll();\n      }\n    });",
            1,
        );
    }

    let drawer_needs_anchor = "    const needsPair =\n      svcReady &&\n      state.dashboard?.enforcement === \"active\" &&\n      (state.dashboard?.connections?.length ?? 0) === 0;";
    if !out.contains(drawer_needs_anchor) {
        bail!("bridge_overlay.js 未找到 renderDrawer needsPair 锚点");
    }
    out = out.replacen(
        drawer_needs_anchor,
        "    const needsPair = svcReady && isProfileNeedsPair(state.dashboard);",
        1,
    );

    let head_act_anchor = "      recordsSwitchBtn.addEventListener(\"click\", () => openOrToggleDrawer(\"records\"));\n      headActions.push(recordsSwitchBtn);";
    if out.contains(head_act_anchor) {
        let head_act_rep = "      recordsSwitchBtn.addEventListener(\"click\", () => openOrToggleDrawer(\"records\"));\n      const pairSwitchBtn = el(\n        \"button\",\n        {\n          type: \"button\",\n          class: \"gb-mini-btn\",\n          \"data-action\": \"open-setup-drawer\",\n          title: tr(\"overlay.drawerSetupPair\"),\n          \"aria-label\": tr(\"overlay.drawerSetupPair\"),\n        },\n        [svgIcon(\"terminal\", 14)]\n      );\n      pairSwitchBtn.addEventListener(\"click\", () => openOrToggleDrawer(\"setup\"));\n      headActions.push(pairSwitchBtn, recordsSwitchBtn);";
        out = out.replacen(head_act_anchor, head_act_rep, 1);
    }

    let drawer_empty_conn_anchor = "      } else if (!notInstalled && dash.connections.length === 0) {";
    if out.contains(drawer_empty_conn_anchor) {
        out = out.replacen(
            drawer_empty_conn_anchor,
            "      } else if (!notInstalled && isProfileNeedsPair(dash)) {",
            1,
        );
    }

    let top_needs_anchor = "    const needsPair =\n      svcState === \"ready\" &&\n      dash?.enforcement === \"active\" &&\n      (dash?.connections?.length ?? 0) === 0;\n\n    if (svcState === \"error\" || svcState === \"offline\" || needsPair) {\n      const guideBtn = el(\n        \"button\",\n        {\n          type: \"button\",\n          class: \"gb-bar-btn\",\n          \"data-tone\": \"cobalt\",\n          \"data-active\": String(state.drawerTab === \"setup\"),\n        },\n        [svgIcon(\"terminal\", 12), el(\"span\", { text: needsPair ? tr(\"overlay.barPairGemini\") : tr(\"overlay.barConnectLocal\") })]\n      );";
    if !out.contains(top_needs_anchor) {
        bail!("bridge_overlay.js 未找到 renderTop needsPair 锚点");
    }
    let top_needs_rep = "    const needsPair = svcState === \"ready\" && isProfileNeedsPair(dash);\n\n    if (svcState === \"error\" || svcState === \"offline\" || needsPair) {\n      const pendingBarLabel = needsPair ? agyPendingPairingHint(dash, true) : null;\n      const guideBtn = el(\n        \"button\",\n        {\n          type: \"button\",\n          class: \"gb-bar-btn\",\n          \"data-tone\": pendingBarLabel ? \"warn\" : \"cobalt\",\n          \"data-active\": String(state.drawerTab === \"setup\"),\n        },\n        [svgIcon(\"terminal\", 12), el(\"span\", { text: needsPair ? (pendingBarLabel || tr(\"overlay.barPairGemini\")) : tr(\"overlay.barConnectLocal\") })]\n      );";
    out = out.replacen(top_needs_anchor, top_needs_rep, 1);

    Ok(out)
}

/// 对本机已安装的 `native_host.py`（含 venv site-packages 与源码仓）及 Firefox 扩展 `bridge_overlay.js` 执行幂等隔离补丁。
pub fn apply_agy_route_bridge_patches(agy_data_dir: &Path) -> Result<usize> {
    let mut patched_files = 0usize;
    let state_dir = resolve_gemini_bridge_state_dir();

    // 1. 修补 native_host.py（源码仓 + 运行中 venv site-packages，短进程实时生效且无需重启在线隧道）
    let mut py_candidates = vec![
        agy_data_dir
            .join("gemini-bridge-repo")
            .join("backend")
            .join("gemini_bridge")
            .join("native_host.py"),
    ];
    #[cfg(windows)]
    {
        py_candidates.push(
            state_dir
                .join("install")
                .join("venv")
                .join("Lib")
                .join("site-packages")
                .join("gemini_bridge")
                .join("native_host.py"),
        );
    }
    #[cfg(not(windows))]
    {
        let lib_dir = state_dir.join("install").join("venv").join("lib");
        if let Ok(entries) = std::fs::read_dir(&lib_dir) {
            for ent in entries.flatten() {
                let p = ent
                    .path()
                    .join("site-packages")
                    .join("gemini_bridge")
                    .join("native_host.py");
                if p.is_file() {
                    py_candidates.push(p);
                }
            }
        }
    }

    for py_path in py_candidates {
        if py_path.is_file()
            && let Ok(raw) = std::fs::read_to_string(&py_path)
            && !raw.contains(NATIVE_HOST_PATCH_MARKER)
            && let Ok(patched) = patch_native_host_py_source(&raw)
            && std::fs::write(&py_path, patched).is_ok()
        {
            patched_files += 1;
        }
    }

    // 2. 修补 Firefox 隔离扩展产物 bridge_overlay.js
    if let Some(addon_dir) = detect_firefox_addon_dir(agy_data_dir) {
        let overlay_js = addon_dir.join("bridge_overlay.js");
        if overlay_js.is_file()
            && let Ok(raw) = std::fs::read_to_string(&overlay_js)
            && !raw.contains(OVERLAY_JS_PATCH_MARKER)
            && let Ok(patched) = patch_firefox_overlay_js_source(&raw)
            && std::fs::write(&overlay_js, patched).is_ok()
        {
            patched_files += 1;
        }
    }

    Ok(patched_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_tunnel_url_extraction_and_mcp_formatting_work() {
        let log = "2026-12-09T06:15:00Z INF |  https://quiet-river-4291.trycloudflare.com  |";
        let origin = extract_quick_tunnel_origin(log).unwrap();
        assert_eq!(origin, "https://quiet-river-4291.trycloudflare.com");
        assert_eq!(
            format_mcp_endpoint(&origin).as_deref(),
            Some("https://quiet-river-4291.trycloudflare.com/mcp")
        );
        assert_eq!(format_mcp_endpoint("http://127.0.0.1:47645"), None);
    }

    #[test]
    fn native_messaging_v1_frame_roundtrip_works() {
        let req = json!({ "v": 1, "op": "dashboard.get" });
        let frame = encode_native_frame(&req).unwrap();
        assert_eq!(frame.len(), 4 + serde_json::to_vec(&req).unwrap().len());
        let decoded = decode_native_frame(&frame).unwrap();
        assert_eq!(decoded, req);
    }

    #[test]
    fn projects_json_parser_sorts_default_first() {
        let raw = r#"{
            "default": "sandbox",
            "projects": {
                "alpha": {"root": "/tmp/alpha", "tasks": {}},
                "sandbox": {"root": "/Users/demo/Code/sandbox", "tasks": {}}
            }
        }"#;
        let items = parse_projects_json_str(raw);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "sandbox");
        assert!(items[0].is_default);
        assert_eq!(items[1].id, "alpha");
        assert!(!items[1].is_default);
    }

    #[test]
    fn log_redactor_masks_named_tunnel_token() {
        let tok = "eyJhIjoiMTIzNDU2Nzg5MCIsInQiOiJhYmNkZWZnaCJ9";
        let line = format!("starting cloudflared --tunnel-token {tok} now");
        let redacted = redact_sensitive_log(&line, tok);
        assert!(!redacted.contains(tok));
        assert!(redacted.contains("[REDACTED_TUNNEL_TOKEN]"));
    }

    #[test]
    fn extract_pairing_ticket_accepts_raw_url_and_cli_command() {
        let hex48 = "0123456789abcdef0123456789abcdef0123456789abcdef";
        let b64_32 = "AbCdEfGhIjKlMnOpQrStUvWxYz0123_-";

        assert_eq!(extract_pairing_ticket(hex48).unwrap(), hex48);
        assert_eq!(
            extract_pairing_ticket(&format!("  gemini-bridge approve {hex48}  ")).unwrap(),
            hex48
        );
        assert_eq!(
            extract_pairing_ticket(&format!(
                "https://demo-tunnel.trycloudflare.com/owner/{hex48}?continue=1"
            ))
            .unwrap(),
            hex48
        );
        assert_eq!(
            extract_pairing_ticket(&format!("gemini-bridge approve {b64_32}")).unwrap(),
            b64_32
        );
        assert!(extract_pairing_ticket("gemini-bridge approve <pairing-code>").is_err());
        assert!(extract_pairing_ticket("   ").is_err());
    }

    #[test]
    fn parse_native_manifest_launcher_path_extracts_path() {
        let raw = r#"{
            "name": "com.geminibridge.host",
            "path": "/tmp/custom-gemini-bridge/native-host",
            "type": "stdio"
        }"#;
        assert_eq!(
            parse_native_manifest_launcher_path(raw),
            Some(PathBuf::from("/tmp/custom-gemini-bridge/native-host"))
        );
        assert_eq!(parse_native_manifest_launcher_path("{}"), None);
    }

    #[test]
    fn inspect_owner_pairing_progress_counts_unexpired_pending_and_approved() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "agy-route-gb-owner-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("owner.sqlite3");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE records(kind TEXT, k TEXT, client TEXT, expiry INTEGER, data TEXT, PRIMARY KEY(kind,k));",
            )
            .unwrap();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            conn.execute(
                "INSERT INTO records VALUES ('pending', 'k1', 'c1', ?1, '[\"c1\",{},false]')",
                [now + 300],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO records VALUES ('pending', 'k2', 'c1', ?1, '[\"c1\",{},true]')",
                [now + 180],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO records VALUES ('pending', 'k3_expired', 'c1', ?1, '[\"c1\",{},true]')",
                [now - 10],
            )
            .unwrap();
        }
        let (wait_approve, wait_continue) = inspect_owner_pairing_progress(&tmp_dir);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert_eq!(wait_approve, 1);
        assert_eq!(wait_continue, 1);
    }

    #[test]
    fn bridge_patches_are_idempotent() {
        let sample_py = "def dashboard():\n    return {\n        \"service\": {\"state\": \"ready\" if instance else \"offline\", **service},\n    }\n";
        let p1 = patch_native_host_py_source(sample_py).unwrap();
        assert!(p1.contains(NATIVE_HOST_PATCH_MARKER));
        let p2 = patch_native_host_py_source(&p1).unwrap();
        assert_eq!(p1, p2);
    }

    #[test]
    fn normalize_public_origin_handles_mcp_suffix_and_rejects_invalid_hosts() {
        assert_eq!(
            normalize_public_origin("https://mcp.example.com/mcp/").unwrap(),
            "https://mcp.example.com"
        );
        assert_eq!(
            normalize_public_origin("  https://bridge.my-domain.org/  ").unwrap(),
            "https://bridge.my-domain.org"
        );
        assert!(normalize_public_origin("http://mcp.example.com").is_err());
        assert!(normalize_public_origin("https://localhost:47645").is_err());
        assert!(normalize_public_origin("https://127.0.0.1").is_err());
        assert!(normalize_public_origin("https://1.2.3.4").is_err());
        assert!(normalize_public_origin("https://mcp.example.com/extra/path").is_err());
    }

    #[test]
    fn validate_ssh_target_blocks_option_injection() {
        assert_eq!(
            validate_ssh_target("user@vps.example.com").unwrap(),
            "user@vps.example.com"
        );
        assert_eq!(validate_ssh_target("my-vps-alias").unwrap(), "my-vps-alias");
        assert!(validate_ssh_target("-oProxyCommand=calc").is_err());
        assert!(validate_ssh_target("user@host extra").is_err());
        assert!(validate_ssh_target("   ").is_err());
    }

    #[test]
    fn reverse_proxy_templates_reflect_custom_settings() {
        let mut s = AppSettings::default();
        s.gemini_bridge_port = 47645;
        s.gemini_bridge_custom_origin = "https://mcp.demo.dev/mcp".to_string();
        s.gemini_bridge_ssh_target = "deploy@demo.dev".to_string();
        s.gemini_bridge_ssh_port = 2222;
        s.gemini_bridge_ssh_remote_port = 18888;
        let tpl = build_reverse_proxy_templates(&s);
        assert_eq!(tpl.host, "mcp.demo.dev");
        assert!(tpl.caddy.contains("mcp.demo.dev"));
        assert!(tpl.caddy.contains("reverse_proxy 127.0.0.1:18888"));
        assert!(tpl.nginx.contains("proxy_pass http://127.0.0.1:18888"));
        assert!(tpl.ssh_cmd.contains("-p 2222"));
        assert!(tpl.ssh_cmd.contains("-R 127.0.0.1:18888:127.0.0.1:47645 deploy@demo.dev"));
        assert!(tpl.frpc.contains("remotePort = 18888"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn supervisor_stop_and_drop_reap_entire_unix_process_group_without_orphans() {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }

        // 1. 验证 stop() 向 -pgid 广播 SIGTERM 并经 ProcessTreeGuard 彻底回收父/孙进程
        let mut cmd1 = Command::new("/bin/sh");
        cmd1.args(["-c", "sleep 60 & echo $!; wait"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd1.process_group(0);

        let mut child1 = cmd1.spawn().expect("spawn sh #1 in own process group");
        let child1_pid = child1.id().expect("child1 pid") as i32;
        let guard1 = crate::core::process::ProcessTreeGuard::attach(&child1);
        let stdout1 = child1.stdout.take().unwrap();
        let mut reader1 = BufReader::new(stdout1).lines();
        let grandchild1_pid: i32 = tokio::time::timeout(Duration::from_secs(3), reader1.next_line())
            .await
            .expect("grandchild1 pid timeout")
            .expect("read stdout1")
            .expect("grandchild1 pid line")
            .trim()
            .parse()
            .expect("valid grandchild1 pid");
        assert_eq!(unsafe { kill(grandchild1_pid, 0) }, 0);

        let sup1 = GeminiBridgeSupervisor::new();
        {
            let mut g = sup1.inner.lock().await;
            g.child = Some(child1);
            g.child_tree_guard = guard1;
        }
        sup1.stop().await;
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_ne!(unsafe { kill(child1_pid, 0) }, 0, "parent sh #1 should be dead");
        assert_ne!(
            unsafe { kill(grandchild1_pid, 0) },
            0,
            "grandchild sleep #1 should be reaped by stop()"
        );

        // 2. 验证未显式调用 stop() 且进程忽略 SIGTERM 时，Drop 仍经 ProcessTreeGuard 强回收整个进程组
        let mut cmd2 = Command::new("/bin/sh");
        cmd2.args(["-c", "trap '' TERM; sleep 60 & echo $!; wait"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd2.process_group(0);

        let mut child2 = cmd2.spawn().expect("spawn sh #2 in own process group");
        let child2_pid = child2.id().expect("child2 pid") as i32;
        let guard2 = crate::core::process::ProcessTreeGuard::attach(&child2);
        let stdout2 = child2.stdout.take().unwrap();
        let mut reader2 = BufReader::new(stdout2).lines();
        let grandchild2_pid: i32 = tokio::time::timeout(Duration::from_secs(3), reader2.next_line())
            .await
            .expect("grandchild2 pid timeout")
            .expect("read stdout2")
            .expect("grandchild2 pid line")
            .trim()
            .parse()
            .expect("valid grandchild2 pid");
        assert_eq!(unsafe { kill(grandchild2_pid, 0) }, 0);

        let sup2 = GeminiBridgeSupervisor::new();
        {
            let mut g = sup2.inner.lock().await;
            g.child = Some(child2);
            g.child_tree_guard = guard2;
        }
        drop(sup2);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_ne!(unsafe { kill(child2_pid, 0) }, 0, "parent sh #2 should be dead on drop");
        assert_ne!(
            unsafe { kill(grandchild2_pid, 0) },
            0,
            "grandchild sleep #2 should be reaped on drop"
        );
    }
}
