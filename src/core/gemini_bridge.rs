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
    pub workspaces: Vec<GeminiBridgeWorkspaceItem>,
    pub recent_logs: Vec<String>,
    pub last_error: Option<String>,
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

/// 探测本机 Native Host 启动器可执行文件。
pub fn detect_native_host_launcher() -> Option<PathBuf> {
    let state = resolve_gemini_bridge_state_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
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

/// 批准浏览器端弹出的 Gemini 配对码（等价于 `gemini-bridge approve <code>`）。
pub async fn approve_pairing_code(agy_data_dir: &Path, raw_code: &str) -> Result<String> {
    let code = raw_code.trim();
    if code.is_empty() {
        bail!("请先粘贴 Gemini 网页弹出的配对码");
    }
    if code.chars().any(|c| c.is_control() || c.is_whitespace()) {
        bail!("配对码格式无效（不应包含空格或控制字符）");
    }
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
        .arg(code)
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
    Ok("已成功批准本机 Gemini Bridge 配对！请回到隔离浏览器继续完成绑定并刷新页面".to_string())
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

    // 5. 若当前尚未登记任何项目，自动初始化一个隔离沙盒测试目录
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

        if let Some(err) = stderr {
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
            });
        }

        // 等待最多 25 秒让 cloudflared 拿到公网 HTTPS URL 并完成本地 uvicorn 监听
        let deadline = tokio::time::Instant::now() + Duration::from_secs(25);
        loop {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let mut g = self.inner.lock().await;
            if let Some(ref mut ch) = g.child
                && let Ok(Some(status)) = ch.try_wait()
            {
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
            if let Some(ref origin) = g.public_origin {
                let mcp = format!("{origin}/mcp");
                return Ok(format!("Gemini Bridge 隧道已就绪: {mcp}"));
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
            workspaces,
            recent_logs,
            last_error,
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
}
