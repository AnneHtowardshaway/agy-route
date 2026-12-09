//! 社区热门 ACP 客户端无损一键配置与 2ACP 统一入口片段生成：
//! - T3 Code：`~/.t3/userdata/settings.json`（支持 `T3CODE_HOME` / `T3_HOME`）-> `providerInstances["agy-route"]`
//! - Orca：原生通过 `PATH` 拉起 `agy acp`，一键开启 `agy` 托管即可零配置直连 2ACP 聚合路由
//! - OpenClaw / `acpx`：`~/.acpx/config.json` -> `agents["agy-route"]`
//! - Zed 编辑器：`%APPDATA%\Zed\settings.json`（Unix 为 `~/.config/zed/settings.json`）-> `agent_servers["Antigravity (agy-route)"]`
//!
//! 所有配置文件修改前均自动留存首次 `.agy-route.bak` 备份并使用原子写，绝不破坏已有配置。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::core::cli_shims::{
    inspect_cli_shim_status, install_cli_shims, resolve_cli_binary_path, sync_cli_shims_if_installed,
};
use crate::core::keyring_win::atomic_write;
use crate::core::models::AppSettings;
use crate::core::storage::{Store, resolve_data_dir};

pub const ACP_SERVER_DISPLAY_NAME: &str = "Antigravity (agy-route)";
pub const ACP_ACPX_AGENT_KEY: &str = "agy-route";
pub const ACP_T3CODE_INSTANCE_ID: &str = "agy-route";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AcpConfigStatus {
    pub cli_path: String,
    pub recommended_args: Vec<String>,
    pub command_line_preview: String,
    pub generic_json_snippet: String,
    pub t3code_snippet: String,
    pub zed_snippet: String,
    pub acpx_snippet: String,
    pub ai_setup_prompt: String,
    pub t3code_config_path: String,
    pub t3code_installed: bool,
    pub t3code_command: Option<String>,
    pub orca_detected: bool,
    pub orca_shim_ready: bool,
    pub orca_installed: bool,
    pub orca_hint_path: String,
    pub acpx_config_path: String,
    pub acpx_installed: bool,
    pub acpx_command: Option<String>,
    pub zed_config_path: String,
    pub zed_installed: bool,
    pub zed_command: Option<String>,
}

/// 解析 T3 Code 服务端 `settings.json` 路径：
/// 优先 `T3CODE_HOME` / `T3_HOME` 环境变量，默认 `~/.t3/userdata/settings.json`。
pub fn t3code_acp_config_path() -> Result<PathBuf> {
    for env_key in ["T3CODE_HOME", "T3_HOME"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed).join("userdata").join("settings.json"));
            }
        }
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".t3").join("userdata").join("settings.json"))
}

pub fn zed_acp_config_path() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(cfg) = dirs::config_dir() {
            return Ok(cfg.join("Zed").join("settings.json"));
        }
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".config").join("zed").join("settings.json"))
}

pub fn acpx_acp_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".acpx").join("config.json"))
}

/// 检测本机是否实际安装了 Orca（避免仅开启 `agy` 托管时误报“已接入”）。
pub fn detect_orca_installation() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let l = PathBuf::from(local);
            candidates.push(l.join("Programs").join("Orca").join("Orca.exe"));
            candidates.push(l.join("Programs").join("orca").join("Orca.exe"));
            candidates.push(l.join("orca").join("Orca.exe"));
        }
        if let Ok(roaming) = std::env::var("APPDATA") {
            let r = PathBuf::from(roaming);
            candidates.push(r.join("Orca"));
            candidates.push(r.join("orca"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Orca.app"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications").join("Orca.app"));
            candidates.push(home.join("Library").join("Application Support").join("Orca"));
        }
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".orca"));
    }
    for p in candidates {
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        let bin = if cfg!(windows) { "orca.exe" } else { "orca" };
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join(bin);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// 根据当前 `AppSettings` 拼装推荐的 `agy-route-cli` ACP 启动参数。
pub fn build_acp_cli_args(settings: &AppSettings) -> Vec<String> {
    let mut args = vec!["acp".to_string()];
    let strategy = settings.acp_strategy.trim();
    if !strategy.is_empty() && strategy != "sequential" {
        args.push("--strategy".to_string());
        args.push(strategy.to_string());
    }
    if !settings.acp_auto_failover {
        args.push("--no-failover".to_string());
    }
    if settings.acp_dangerously_skip_permissions {
        args.push("--dangerously-skip-permissions".to_string());
    }
    args
}

/// T3 Code `providerInstances["agy-route"]`（对齐 `pingdotgg/t3code` `acpRegistry` Local ACP schema）。
pub fn build_t3code_provider_entry(cli_exe: &Path, args: &[String]) -> Value {
    json!({
        "driver": "acpRegistry",
        "displayName": ACP_SERVER_DISPLAY_NAME,
        "enabled": true,
        "config": {
            "source": "local",
            "commandPath": cli_exe.display().to_string(),
            "commandArgs": args
        }
    })
}

pub fn build_t3code_snippet(cli_exe: &Path, args: &[String]) -> String {
    let doc = json!({
        "providerInstances": {
            ACP_T3CODE_INSTANCE_ID: build_t3code_provider_entry(cli_exe, args)
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn build_agent_server_entry(cli_exe: &Path, args: &[String]) -> Value {
    json!({
        "type": "custom",
        "command": cli_exe.display().to_string(),
        "args": args,
        "env": {}
    })
}

pub fn build_acpx_agent_entry(cli_exe: &Path, args: &[String]) -> Value {
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(cli_exe.display().to_string());
    argv.extend(args.iter().cloned());
    json!({ "argv": argv })
}

pub fn build_agent_servers_snippet(cli_exe: &Path, args: &[String]) -> String {
    let doc = json!({
        "agent_servers": {
            ACP_SERVER_DISPLAY_NAME: build_agent_server_entry(cli_exe, args)
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn build_generic_acp_snippet(cli_exe: &Path, args: &[String]) -> String {
    let doc = json!({
        "name": ACP_SERVER_DISPLAY_NAME,
        "command": cli_exe.display().to_string(),
        "args": args
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn build_acpx_snippet(cli_exe: &Path, args: &[String]) -> String {
    let doc = json!({
        "agents": {
            ACP_ACPX_AGENT_KEY: build_acpx_agent_entry(cli_exe, args)
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn build_acp_ai_setup_prompt(cli_exe: &Path, args: &[String]) -> String {
    let exe_str = cli_exe.display().to_string();
    let args_joined = args.join(" ");
    let t3code_json = build_t3code_snippet(cli_exe, args);
    let acpx_json = build_acpx_snippet(cli_exe, args);
    let zed_json = build_agent_servers_snippet(cli_exe, args);
    format!(
        "请帮我将本地 `agy-route` 2ACP 多账号聚合路由器接入当前客户端的 ACP 配置（保留其他已有 Agent，不要覆盖）：\n\
         \n\
         - **名称**：`{ACP_SERVER_DISPLAY_NAME}`\n\
         - **协议**：标准 ACP v1（JSON-RPC 2.0 over `stdio`，底层透明运行官方 `agy acp`，自动多账号池调度 + 独立 HTTP 代理隔离 + 零系统 Keyring 竞争）\n\
         - **可执行路径**：`{exe_str}`\n\
         - **参数**：`{args_joined}`\n\
         \n\
         ### 1) T3 Code (`~/.t3/userdata/settings.json`)\n\
         ```json\n\
         {t3code_json}\n\
         ```\n\
         \n\
         ### 2) Orca\n\
         在 `agy-route` 开启「`agy` 托管指向 `agyr`」后，Orca 内置 Antigravity 会自动经 `PATH` 命中 `agy acp` 并转发至 2ACP 聚合路由。\n\
         \n\
         ### 3) OpenClaw / `acpx` (`~/.acpx/config.json`)\n\
         ```json\n\
         {acpx_json}\n\
         ```\n\
         \n\
         ### 4) Zed (`settings.json`)\n\
         ```json\n\
         {zed_json}\n\
         ```"
    )
}

fn read_installed_t3code_provider(path: &Path) -> (bool, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (false, None);
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(root) = serde_json::from_str::<Value>(trimmed) else {
        return (false, None);
    };
    let Some(instances) = root.get("providerInstances").and_then(|v| v.as_object()) else {
        return (false, None);
    };
    if let Some(entry) = instances.get(ACP_T3CODE_INSTANCE_ID) {
        if let Some(cmd) = entry
            .get("config")
            .and_then(|c| c.get("commandPath"))
            .and_then(|v| v.as_str())
        {
            return (true, Some(cmd.to_string()));
        }
    }
    (false, None)
}

fn read_installed_agent_server(path: &Path) -> (bool, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (false, None);
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(root) = serde_json::from_str::<Value>(trimmed) else {
        return (false, None);
    };
    let Some(servers) = root.get("agent_servers").and_then(|v| v.as_object()) else {
        return (false, None);
    };
    if let Some(cmd) = servers
        .get(ACP_SERVER_DISPLAY_NAME)
        .and_then(|e| e.get("command"))
        .and_then(|v| v.as_str())
    {
        return (true, Some(cmd.to_string()));
    }
    (false, None)
}

fn read_installed_acpx_agent(path: &Path) -> (bool, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (false, None);
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(root) = serde_json::from_str::<Value>(trimmed) else {
        return (false, None);
    };
    let Some(agents) = root.get("agents").and_then(|v| v.as_object()) else {
        return (false, None);
    };
    if let Some(entry) = agents.get(ACP_ACPX_AGENT_KEY) {
        if let Some(cmd) = entry
            .get("argv")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
        {
            return (true, Some(cmd.to_string()));
        }
        if let Some(cmd) = entry.get("command").and_then(|v| v.as_str()) {
            return (true, Some(cmd.to_string()));
        }
    }
    (false, None)
}

pub fn inspect_acp_config_status(settings: &AppSettings) -> AcpConfigStatus {
    let cli_exe = resolve_cli_binary_path().unwrap_or_else(|_| PathBuf::from("agy-route-cli.exe"));
    let args = build_acp_cli_args(settings);
    let command_line_preview = format!("\"{}\" {}", cli_exe.display(), args.join(" "));
    let t3code_snippet = build_t3code_snippet(&cli_exe, &args);
    let zed_snippet = build_agent_servers_snippet(&cli_exe, &args);
    let generic_json_snippet = build_generic_acp_snippet(&cli_exe, &args);
    let acpx_snippet = build_acpx_snippet(&cli_exe, &args);
    let ai_setup_prompt = build_acp_ai_setup_prompt(&cli_exe, &args);

    let t3_path = t3code_acp_config_path().ok();
    let (t3_installed, t3_cmd) = t3_path
        .as_deref()
        .map(read_installed_t3code_provider)
        .unwrap_or((false, None));

    let shim_st = resolve_data_dir()
        .map(|dir| inspect_cli_shim_status(&dir, settings.cli_override_agy))
        .unwrap_or_default();
    let orca_detected = detect_orca_installation().is_some();
    let orca_shim_ready = shim_st.installed
        && shim_st.override_agy
        && shim_st.generated_commands.iter().any(|c| c == "agy");
    let orca_installed = orca_detected && orca_shim_ready;
    let orca_hint_path = match (orca_detected, orca_shim_ready) {
        (true, true) => format!("已通过 PATH 托管 agy acp · {}", shim_st.shims_dir),
        (true, false) => "已检测到 Orca · 开启 agy 命令托管后自动直连 2ACP".to_string(),
        (false, true) => "未检测到 Orca（agy 托管已就绪，安装 Orca 后自动直连 2ACP）".to_string(),
        (false, false) => "未检测到 Orca · 开启 agy 命令托管后自动直连 2ACP".to_string(),
    };

    let acpx_path = acpx_acp_config_path().ok();
    let (acpx_installed, acpx_cmd) = acpx_path
        .as_deref()
        .map(read_installed_acpx_agent)
        .unwrap_or((false, None));

    let zed_path = zed_acp_config_path().ok();
    let (zed_installed, zed_cmd) = zed_path
        .as_deref()
        .map(read_installed_agent_server)
        .unwrap_or((false, None));

    AcpConfigStatus {
        cli_path: cli_exe.display().to_string(),
        recommended_args: args,
        command_line_preview,
        generic_json_snippet,
        t3code_snippet,
        zed_snippet,
        acpx_snippet,
        ai_setup_prompt,
        t3code_config_path: t3_path
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        t3code_installed: t3_installed,
        t3code_command: t3_cmd,
        orca_detected,
        orca_shim_ready,
        orca_installed,
        orca_hint_path,
        acpx_config_path: acpx_path
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        acpx_installed,
        acpx_command: acpx_cmd,
        zed_config_path: zed_path
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        zed_installed,
        zed_command: zed_cmd,
    }
}

fn backup_once(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let bak = PathBuf::from(format!("{}.agy-route.bak", path.display()));
    if !bak.exists() {
        std::fs::copy(path, &bak)
            .with_context(|| format!("写入配置前备份原文件失败: {}", bak.display()))?;
    }
    Ok(())
}

fn read_json_object_or_empty(path: &Path) -> Result<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("读取配置文件失败: {}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(Map::new());
    }
    let val: Value = serde_json::from_str(trimmed).with_context(|| {
        format!(
            "配置文件不是合法 JSON（如含注释请先手动备份检查）: {}",
            path.display()
        )
    })?;
    match val {
        Value::Object(map) => Ok(map),
        _ => anyhow::bail!("配置文件根节点不是 JSON 对象: {}", path.display()),
    }
}

pub fn upsert_t3code_provider_at(path: &Path, cli_exe: &Path, args: &[String]) -> Result<()> {
    let mut root = read_json_object_or_empty(path)?;
    backup_once(path)?;
    let instances = root
        .entry("providerInstances".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let instances_obj = instances
        .as_object_mut()
        .ok_or_else(|| anyhow!("providerInstances 字段不是对象"))?;
    instances_obj.insert(
        ACP_T3CODE_INSTANCE_ID.to_string(),
        build_t3code_provider_entry(cli_exe, args),
    );
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())
}

pub fn remove_t3code_provider_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_json_object_or_empty(path)?;
    let Some(instances_obj) = root
        .get_mut("providerInstances")
        .and_then(|v| v.as_object_mut())
    else {
        return Ok(false);
    };
    let removed = instances_obj.remove(ACP_T3CODE_INSTANCE_ID).is_some();
    if !removed {
        return Ok(false);
    }
    backup_once(path)?;
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())?;
    Ok(true)
}

pub fn upsert_agent_server_at(path: &Path, cli_exe: &Path, args: &[String]) -> Result<()> {
    let mut root = read_json_object_or_empty(path)?;
    backup_once(path)?;
    let servers = root
        .entry("agent_servers".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let servers_obj = servers
        .as_object_mut()
        .ok_or_else(|| anyhow!("agent_servers 字段不是对象"))?;
    servers_obj.insert(
        ACP_SERVER_DISPLAY_NAME.to_string(),
        build_agent_server_entry(cli_exe, args),
    );
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())
}

pub fn remove_agent_server_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_json_object_or_empty(path)?;
    let Some(servers_obj) = root
        .get_mut("agent_servers")
        .and_then(|v| v.as_object_mut())
    else {
        return Ok(false);
    };
    let removed = servers_obj.remove(ACP_SERVER_DISPLAY_NAME).is_some();
    if !removed {
        return Ok(false);
    }
    backup_once(path)?;
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())?;
    Ok(true)
}

pub fn upsert_acpx_agent_at(path: &Path, cli_exe: &Path, args: &[String]) -> Result<()> {
    let mut root = read_json_object_or_empty(path)?;
    backup_once(path)?;
    let agents = root
        .entry("agents".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let agents_obj = agents
        .as_object_mut()
        .ok_or_else(|| anyhow!("agents 字段不是对象"))?;
    agents_obj.insert(
        ACP_ACPX_AGENT_KEY.to_string(),
        build_acpx_agent_entry(cli_exe, args),
    );
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())
}

pub fn remove_acpx_agent_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_json_object_or_empty(path)?;
    let Some(agents_obj) = root.get_mut("agents").and_then(|v| v.as_object_mut()) else {
        return Ok(false);
    };
    let removed = agents_obj.remove(ACP_ACPX_AGENT_KEY).is_some();
    if !removed {
        return Ok(false);
    }
    backup_once(path)?;
    let out = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(&path.to_path_buf(), format!("{out}\n").as_bytes())?;
    Ok(true)
}

/// 通过 `agy` PATH 托管为 Orca 一键启用或停用 2ACP 接入。
pub fn set_orca_acp_via_shim(store: &Store, enable: bool) -> Result<String> {
    let data_dir = resolve_data_dir()?;
    let accounts = store.list_accounts()?;
    let mut settings = store.load_settings()?;
    settings.cli_override_agy = enable;
    if enable {
        settings.acp_enabled = true;
    }
    store.save_settings(&settings)?;
    if enable {
        let st = install_cli_shims(&data_dir, &accounts, true)?;
        Ok(format!("Orca（已通过 {} 托管 agy acp）", st.shims_dir))
    } else {
        sync_cli_shims_if_installed(&data_dir, &accounts, false);
        Ok("Orca（已关闭 agy 托管）".to_string())
    }
}

/// 一键写入 ACP 配置到指定客户端：`"t3code"` | `"orca"` | `"acpx"` | `"zed"` | `"all"`。
pub fn install_acp_to_client_with_store(
    target: &str,
    store: &Store,
    settings: &AppSettings,
) -> Result<Vec<String>> {
    match target.trim().to_ascii_lowercase().as_str() {
        "orca" => Ok(vec![set_orca_acp_via_shim(store, true)?]),
        "all" => {
            let mut updated = install_acp_to_client("all", settings)?;
            if let Ok(orca_msg) = set_orca_acp_via_shim(store, true) {
                updated.push(orca_msg);
            }
            Ok(updated)
        }
        other => install_acp_to_client(other, settings),
    }
}

/// 一键从指定客户端移除 agy-route ACP 接入：`"t3code"` | `"orca"` | `"acpx"` | `"zed"` | `"all"`。
pub fn uninstall_acp_from_client_with_store(target: &str, store: &Store) -> Result<Vec<String>> {
    match target.trim().to_ascii_lowercase().as_str() {
        "orca" => Ok(vec![set_orca_acp_via_shim(store, false)?]),
        "all" => {
            let mut removed = uninstall_acp_from_client("all")?;
            if let Ok(orca_msg) = set_orca_acp_via_shim(store, false) {
                removed.push(orca_msg);
            }
            Ok(removed)
        }
        other => uninstall_acp_from_client(other),
    }
}

/// 一键写入文件型 ACP 配置到指定客户端：`"t3code"` | `"acpx"` | `"zed"` | `"all"`。
pub fn install_acp_to_client(target: &str, settings: &AppSettings) -> Result<Vec<String>> {
    let cli_exe = resolve_cli_binary_path()?;
    let args = build_acp_cli_args(settings);
    let mut updated = Vec::new();
    match target.trim().to_ascii_lowercase().as_str() {
        "t3code" | "t3" => {
            let p = t3code_acp_config_path()?;
            upsert_t3code_provider_at(&p, &cli_exe, &args)?;
            updated.push(format!("T3 Code ({})", p.display()));
        }
        "acpx" | "openclaw" => {
            let p = acpx_acp_config_path()?;
            upsert_acpx_agent_at(&p, &cli_exe, &args)?;
            updated.push(format!("OpenClaw / acpx ({})", p.display()));
        }
        "zed" => {
            let p = zed_acp_config_path()?;
            upsert_agent_server_at(&p, &cli_exe, &args)?;
            updated.push(format!("Zed ({})", p.display()));
        }
        "all" => {
            for sub in ["t3code", "acpx", "zed"] {
                if let Ok(mut items) = install_acp_to_client(sub, settings) {
                    updated.append(&mut items);
                }
            }
        }
        other => {
            anyhow::bail!("不支持的 ACP 客户端目标: {other}（可选 t3code | orca | acpx | zed | all）")
        }
    }
    Ok(updated)
}

/// 一键从文件型客户端移除 agy-route ACP 条目（不破坏其他 Agent 配置）。
pub fn uninstall_acp_from_client(target: &str) -> Result<Vec<String>> {
    let mut removed = Vec::new();
    match target.trim().to_ascii_lowercase().as_str() {
        "t3code" | "t3" => {
            let p = t3code_acp_config_path()?;
            if remove_t3code_provider_at(&p)? {
                removed.push(format!("T3 Code ({})", p.display()));
            }
        }
        "acpx" | "openclaw" => {
            let p = acpx_acp_config_path()?;
            if remove_acpx_agent_at(&p)? {
                removed.push(format!("OpenClaw / acpx ({})", p.display()));
            }
        }
        "zed" => {
            let p = zed_acp_config_path()?;
            if remove_agent_server_at(&p)? {
                removed.push(format!("Zed ({})", p.display()));
            }
        }
        "all" => {
            for sub in ["t3code", "acpx", "zed"] {
                if let Ok(mut items) = uninstall_acp_from_client(sub) {
                    removed.append(&mut items);
                }
            }
        }
        other => {
            anyhow::bail!("不支持的 ACP 客户端目标: {other}（可选 t3code | orca | acpx | zed | all）")
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn upsert_and_remove_t3code_provider_preserves_existing_settings() {
        let tmp = std::env::temp_dir().join(format!("agy_t3_cfg_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let cfg = tmp.join("settings.json");
        std::fs::write(
            &cfg,
            r#"{"theme":"dark","providerInstances":{"claude":{"driver":"claude","enabled":true}}}"#,
        )
        .unwrap();

        let cli = PathBuf::from(r"C:\tools\agy-route-cli.exe");
        let args = vec!["acp".to_string(), "--dangerously-skip-permissions".to_string()];
        upsert_t3code_provider_at(&cfg, &cli, &args).unwrap();

        assert!(PathBuf::from(format!("{}.agy-route.bak", cfg.display())).is_file());
        let (installed, cmd) = read_installed_t3code_provider(&cfg);
        assert!(installed);
        assert_eq!(cmd.as_deref(), Some(r"C:\tools\agy-route-cli.exe"));

        let root: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(root["theme"], "dark");
        assert!(root["providerInstances"]["claude"].is_object());
        assert_eq!(root["providerInstances"]["agy-route"]["driver"], "acpRegistry");
        assert_eq!(
            root["providerInstances"]["agy-route"]["config"]["source"],
            "local"
        );
        assert_eq!(
            root["providerInstances"]["agy-route"]["config"]["commandPath"],
            r"C:\tools\agy-route-cli.exe"
        );
        assert_eq!(
            root["providerInstances"]["agy-route"]["config"]["commandArgs"][0],
            "acp"
        );

        assert!(remove_t3code_provider_at(&cfg).unwrap());
        assert!(!read_installed_t3code_provider(&cfg).0);
        let root2: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(root2["providerInstances"]["claude"].is_object());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn upsert_and_remove_agent_server_preserves_existing_entries_and_creates_backup() {
        let tmp = std::env::temp_dir().join(format!("agy_acp_cfg_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let cfg = tmp.join("settings.json");
        std::fs::write(
            &cfg,
            r#"{"theme":"dark","agent_servers":{"OtherAgent":{"command":"other","args":["acp"]}}}"#,
        )
        .unwrap();

        let cli = PathBuf::from(r"C:\tools\agy-route-cli.exe");
        let args = vec!["acp".to_string()];
        upsert_agent_server_at(&cfg, &cli, &args).unwrap();

        assert!(PathBuf::from(format!("{}.agy-route.bak", cfg.display())).is_file());
        let (installed, cmd) = read_installed_agent_server(&cfg);
        assert!(installed);
        assert_eq!(cmd.as_deref(), Some(r"C:\tools\agy-route-cli.exe"));

        let root: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(root["theme"], "dark");
        assert!(root["agent_servers"]["OtherAgent"].is_object());

        assert!(remove_agent_server_at(&cfg).unwrap());
        let (installed_after, _) = read_installed_agent_server(&cfg);
        assert!(!installed_after);
        let root2: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(root2["agent_servers"]["OtherAgent"].is_object());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn upsert_and_remove_acpx_agent_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("agy_acpx_cfg_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let cfg = tmp.join("config.json");
        let cli = PathBuf::from(r"C:\tools\agy-route-cli.exe");
        let args = vec!["acp".to_string()];

        upsert_acpx_agent_at(&cfg, &cli, &args).unwrap();
        let (installed, cmd) = read_installed_acpx_agent(&cfg);
        assert!(installed);
        assert_eq!(cmd.as_deref(), Some(r"C:\tools\agy-route-cli.exe"));

        assert!(remove_acpx_agent_at(&cfg).unwrap());
        assert!(!read_installed_acpx_agent(&cfg).0);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
