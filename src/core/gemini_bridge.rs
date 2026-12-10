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
    AppSettings, DEFAULT_GEMINI_BRIDGE_APPROVAL_WAIT_SECS, DEFAULT_GEMINI_BRIDGE_PORT,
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

/// 一键自动安装或修复缺失的 `cloudflared` + `Gemini-Bridge` 仓库/扩展构建/Native Host 注册。
pub async fn install_or_repair_components(
    agy_data_dir: &Path,
    proxy_url_opt: Option<&str>,
) -> Result<String> {
    std::fs::create_dir_all(agy_data_dir)?;
    let bin_dir = dirs::home_dir()
        .map(|h| h.join(".local").join("bin"))
        .unwrap_or_else(|| agy_data_dir.join("bin"));
    std::fs::create_dir_all(&bin_dir)?;

    // 1. 若缺少 cloudflared，从官方 GitHub Releases latest/download 直链免 sudo 下载安装
    if detect_cloudflared(agy_data_dir).is_none() {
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

    Ok("Gemini Bridge 服务、Firefox 隔离扩展、Native Host 与 cloudflared 已全部就绪！".to_string())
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
    active_port: Option<u16>,
    public_origin: Option<String>,
    logs: VecDeque<String>,
    last_error: Option<String>,
}

/// 由 `agy-route` 守护线程持有的 `gemini-bridge tunnel` 异步子进程托管器。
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

    /// 启动（或重启）受管 `gemini-bridge tunnel` 服务，等待本地服务或公网 HTTPS Origin 就绪。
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
        if detect_cloudflared(agy_data_dir).is_none() {
            bail!("未检测到 cloudflared 隧道客户端，请先点击「一键安装 / 修复组件」");
        }

        let port = if (1024..=65535).contains(&settings.gemini_bridge_port) {
            settings.gemini_bridge_port
        } else {
            DEFAULT_GEMINI_BRIDGE_PORT
        };
        let wait_secs = settings
            .gemini_bridge_approval_wait_secs
            .min(45)
            .max(0);
        let named_origin = settings
            .gemini_bridge_named_origin
            .trim()
            .trim_end_matches('/')
            .to_string();
        let named_token = settings.gemini_bridge_tunnel_token.trim().to_string();
        let use_named = !named_origin.is_empty() && !named_token.is_empty();
        if use_named && !named_origin.starts_with("https://") {
            bail!("固定域名 Origin 必须以 https:// 开头（不含末尾路径）");
        }

        let mut cmd = Command::new(&cli);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.env("PATH", build_enriched_path(agy_data_dir))
            .env("PYTHONUNBUFFERED", "1")
            .arg("tunnel")
            .arg("--port")
            .arg(port.to_string())
            .arg("--approval-wait")
            .arg(wait_secs.to_string());

        if use_named {
            cmd.arg("--origin")
                .arg(&named_origin)
                .arg("--tunnel-token")
                .arg(&named_token);
        }

        if settings.gemini_bridge_use_proxy_for_tunnel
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
            // 显式清理可能继承自宿主终端的损坏代理环境变量，保障 cloudflared 直连干净
            for k in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "https_proxy", "http_proxy", "all_proxy"] {
                cmd.env_remove(k);
            }
        }

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 {} tunnel 失败", cli.display()))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        {
            let mut guard = self.inner.lock().await;
            guard.logs.clear();
            guard.last_error = None;
            guard.active_port = Some(port);
            guard.public_origin = if use_named {
                Some(named_origin.clone())
            } else {
                None
            };
            Self::push_log(
                &mut guard,
                format!(
                    "[agy-route] 正在启动 Gemini Bridge 隧道 (127.0.0.1:{port}, 审批等待 {}s)...",
                    if wait_secs == 0 {
                        DEFAULT_GEMINI_BRIDGE_APPROVAL_WAIT_SECS
                    } else {
                        wait_secs
                    }
                ),
            );
            guard.child = Some(child);
        }

        if let Some(out) = stdout {
            let inner_clone = self.inner.clone();
            let tok_clone = named_token.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = redact_sensitive_log(&line, &tok_clone);
                    let found_origin = extract_quick_tunnel_origin(&clean);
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
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = redact_sensitive_log(&line, &tok_clone);
                    let found_origin = extract_quick_tunnel_origin(&clean);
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

        // 等待最多 25 秒让 cloudflared 拿到公网 HTTPS URL 并完成本地 uvicorn 监听
        let deadline = tokio::time::Instant::now() + Duration::from_secs(25);
        loop {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let exited_status = {
                let mut g = self.inner.lock().await;
                if let Some(ref mut ch) = g.child
                    && let Ok(Some(status)) = ch.try_wait()
                {
                    Some(status)
                } else if let Some(mcp) = g
                    .public_origin
                    .as_ref()
                    .map(|origin| format!("{origin}/mcp"))
                {
                    g.last_error = None;
                    return Ok(format!("Gemini Bridge 隧道已就绪: {mcp}"));
                } else {
                    None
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
                g.active_port = None;
                g.public_origin = None;
                g.last_error = Some(err_tail.clone());
                bail!("Gemini Bridge 隧道启动失败: {err_tail}");
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(format!(
                    "Gemini Bridge 已在后台启动 (127.0.0.1:{port})，正在等待 Cloudflare 分配隧道域名…"
                ));
            }
        }
    }

    /// 优雅停止受管的 `gemini-bridge tunnel` 子进程（同步清理其派生的 `cloudflared` 子进程）。
    pub async fn stop(&self) {
        let child_opt = {
            let mut g = self.inner.lock().await;
            g.active_port = None;
            g.public_origin = None;
            g.child.take()
        };
        if let Some(mut child) = child_opt {
            #[cfg(unix)]
            if let Some(pid) = child.id() {
                unsafe {
                    libc_sigterm(pid as i32);
                }
                if tokio::time::timeout(Duration::from_secs(4), child.wait())
                    .await
                    .is_ok()
                {
                    let mut g = self.inner.lock().await;
                    Self::push_log(&mut g, "[agy-route] Gemini Bridge 隧道已停止".into());
                    return;
                }
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            let mut g = self.inner.lock().await;
            Self::push_log(&mut g, "[agy-route] Gemini Bridge 隧道已停止".into());
        }
    }

    /// 采集四大组件安装状态 + 实时在线服务状态 + 工作区目录清单。
    pub async fn snapshot(&self, agy_data_dir: &Path) -> GeminiBridgeSnapshot {
        let state_dir = resolve_gemini_bridge_state_dir();
        let cli = detect_gemini_bridge_cli();
        let mf_path = expected_native_manifest_path();
        let addon = detect_firefox_addon_dir(agy_data_dir);
        let cf = detect_cloudflared(agy_data_dir);

        let (managed_alive, mut active_port, mut public_origin, recent_logs, last_error) = {
            let mut g = self.inner.lock().await;
            let mut alive = false;
            if let Some(ref mut ch) = g.child {
                match ch.try_wait() {
                    Ok(Some(code)) => {
                        let msg = format!("[agy-route] 隧道进程已退出 ({code})");
                        Self::push_log(&mut g, msg);
                        g.child = None;
                        g.active_port = None;
                        g.public_origin = None;
                    }
                    Ok(None) => alive = true,
                    Err(_) => {
                        g.child = None;
                    }
                }
            }
            (
                alive,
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
}
