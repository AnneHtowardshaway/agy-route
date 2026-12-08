//! Antigravity、Claude Code、Codex CLI 及第三方 Agent 的 MCP Server 统一配置与无损一键写入：
//! - Antigravity：`~/.gemini/config/mcp_config.json` -> `mcpServers["agy-route"]`
//! - Claude Code：`~/.claude.json` -> `mcpServers["agy-route"]`
//! - Codex CLI：`~/.codex/config.toml` -> `[mcp_servers.agy-route]`
//! - 统一配置片段（JSON / TOML）+ 「发给任意 AI 自动配置」的一键提示词。
//! 写入前自动留存 `.agy-route.bak` 备份（首次留存原件），绝不破坏其他已配置的 MCP 服务器。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::core::cli_shims::resolve_cli_binary_path;
use crate::core::keyring_win::atomic_write;

pub const MCP_SERVER_NAME: &str = "agy-route";
const LEGACY_MCP_SERVER_NAME: &str = "agy-switch";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct McpConfigStatus {
    pub cli_path: String,
    pub snippet_json: String,
    pub codex_toml_snippet: String,
    pub ai_setup_prompt: String,
    pub antigravity_config_path: String,
    pub antigravity_installed: bool,
    pub antigravity_command: Option<String>,
    pub claude_config_path: String,
    pub claude_installed: bool,
    pub claude_command: Option<String>,
    pub codex_config_path: String,
    pub codex_installed: bool,
    pub codex_command: Option<String>,
}

pub fn antigravity_mcp_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".gemini").join("config").join("mcp_config.json"))
}

pub fn claude_mcp_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".claude.json"))
}

pub fn codex_mcp_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home.join(".codex").join("config.toml"))
}

pub fn build_mcp_server_entry(cli_exe: &Path) -> Value {
    json!({
        "command": cli_exe.display().to_string(),
        "args": ["mcp"]
    })
}

pub fn build_mcp_snippet_json(cli_exe: &Path) -> String {
    let doc = json!({
        "mcpServers": {
            MCP_SERVER_NAME: build_mcp_server_entry(cli_exe)
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn build_codex_toml_snippet(cli_exe: &Path) -> String {
    let fwd = cli_exe.display().to_string().replace('\\', "/");
    format!(
        "[mcp_servers.{MCP_SERVER_NAME}]\ncommand = \"{fwd}\"\nargs = [\"mcp\"]\n"
    )
}

/// 生成一段结构化、自包含的统一接入提示词：直接发给 Codex / Claude Code / Cursor / Windsurf / 任意第三方 AI 即可让其自动完成配置与验证。
pub fn build_ai_setup_prompt(cli_exe: &Path) -> String {
    let json_snip = build_mcp_snippet_json(cli_exe);
    let toml_snip = build_codex_toml_snippet(cli_exe);
    let exe_str = cli_exe.display().to_string();
    format!(
        "请帮我将本地 `agy-route` MCP Server 接入你当前的 MCP 配置（不要覆盖我现有的其他 MCP 服务器，修改前保留原配置完整性）：\n\
         \n\
         - **Server 名称**：`{MCP_SERVER_NAME}`\n\
         - **传输协议**：`stdio`（标准 MCP JSON-RPC 2.0，零 Node/Python 依赖）\n\
         - **可执行命令**：`\"{exe_str}\" mcp`\n\
         - **暴露工具（6 个）**：`agy_list_accounts`、`agy_run`、`agy_spawn`、`agy_status`、`agy_wait`、`agy_kill`（支持多账号并发隔离调用 `agy` CLI，受 agy-route 白名单与额度保护线约束）\n\
         \n\
         ### 1) JSON 格式（适用于 Antigravity / Claude Code / Cursor / Windsurf / Cline）\n\
         ```json\n\
         {json_snip}\n\
         ```\n\
         \n\
         ### 2) TOML 格式（适用于 OpenAI Codex CLI `~/.codex/config.toml`）\n\
         ```toml\n\
         {toml_snip}```\n\
         \n\
         配置完成后，请帮我确认配置文件 JSON/TOML 语法合法，并在重载后调用 `agy_list_accounts` 验证连通性。"
    )
}

fn read_installed_json_entry(path: &Path) -> (bool, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (false, None);
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(root) = serde_json::from_str::<Value>(trimmed) else {
        return (false, None);
    };
    let Some(servers) = root.get("mcpServers") else {
        return (false, None);
    };
    if let Some(cmd) = servers
        .get(MCP_SERVER_NAME)
        .and_then(|e| e.get("command"))
        .and_then(|v| v.as_str())
    {
        return (true, Some(cmd.to_string()));
    }
    if let Some(legacy_cmd) = servers
        .get(LEGACY_MCP_SERVER_NAME)
        .and_then(|e| e.get("command"))
        .and_then(|v| v.as_str())
    {
        return (
            false,
            Some(format!("[旧版 agy-switch · 点安装即可无缝升级] {legacy_cmd}")),
        );
    }
    (false, None)
}

#[cfg(test)]
fn read_installed_codex_entry(path: &Path) -> Option<String> {
    read_installed_codex_entry_status(path).1
}

fn read_installed_codex_entry_status(path: &Path) -> (bool, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (false, None);
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(doc) = trimmed.parse::<toml_edit::DocumentMut>() else {
        return (false, None);
    };
    let Some(servers) = doc.get("mcp_servers").and_then(|v| v.as_table_like()) else {
        return (false, None);
    };
    if let Some(cmd) = servers
        .get(MCP_SERVER_NAME)
        .and_then(|v| v.as_table_like())
        .and_then(|t| t.get("command"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (true, Some(cmd.to_string()));
    }
    if let Some(legacy_cmd) = servers
        .get(LEGACY_MCP_SERVER_NAME)
        .and_then(|v| v.as_table_like())
        .and_then(|t| t.get("command"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (
            false,
            Some(format!("[旧版 agy-switch · 点安装即可无缝升级] {legacy_cmd}")),
        );
    }
    (false, None)
}

/// 检测本机 Antigravity、Claude Code 与 Codex CLI 的 `agy-route` MCP 配置状态。
pub fn inspect_mcp_config_status() -> McpConfigStatus {
    let cli_exe = resolve_cli_binary_path().unwrap_or_else(|_| {
        if cfg!(windows) {
            PathBuf::from("agy-route-cli.exe")
        } else {
            PathBuf::from("agy-route-cli")
        }
    });
    let ag_path = antigravity_mcp_config_path().unwrap_or_default();
    let claude_path = claude_mcp_config_path().unwrap_or_default();
    let codex_path = codex_mcp_config_path().unwrap_or_default();

    let (ag_installed, ag_cmd) = read_installed_json_entry(&ag_path);
    let (claude_installed, claude_cmd) = read_installed_json_entry(&claude_path);
    let (codex_installed, codex_cmd) = read_installed_codex_entry_status(&codex_path);

    McpConfigStatus {
        cli_path: cli_exe.display().to_string(),
        snippet_json: build_mcp_snippet_json(&cli_exe),
        codex_toml_snippet: build_codex_toml_snippet(&cli_exe),
        ai_setup_prompt: build_ai_setup_prompt(&cli_exe),
        antigravity_config_path: ag_path.display().to_string(),
        antigravity_installed: ag_installed,
        antigravity_command: ag_cmd,
        claude_config_path: claude_path.display().to_string(),
        claude_installed,
        claude_command: claude_cmd,
        codex_config_path: codex_path.display().to_string(),
        codex_installed,
        codex_command: codex_cmd,
    }
}

/// 将 `agy-route` MCP 条目无损合并写入指定 JSON 配置文件（首次修改自动留存 `.agy-route.bak`）。
pub fn upsert_mcp_entry_at(path: &Path, cli_exe: &Path) -> Result<()> {
    let mut root = if path.exists() {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("读取 MCP 配置文件失败: {}", path.display()))?;
        let bak = PathBuf::from(format!("{}.agy-route.bak", path.display()));
        if !bak.exists() {
            let _ = std::fs::write(&bak, &raw);
        }
        let trimmed = raw.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str::<Value>(trimmed)
                .with_context(|| format!("解析 MCP 配置文件 JSON 失败: {}", path.display()))?
        }
    } else {
        Value::Object(Map::new())
    };

    let obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("配置文件根节点不是 JSON 对象: {}", path.display()))?;
    let servers = obj
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| anyhow!("配置文件 mcpServers 字段不是 JSON 对象"))?;
    servers.remove(LEGACY_MCP_SERVER_NAME);
    servers.insert(MCP_SERVER_NAME.into(), build_mcp_server_entry(cli_exe));

    let serialized = serde_json::to_string_pretty(&root)?;
    atomic_write(&path.to_path_buf(), serialized.as_bytes())
        .with_context(|| format!("写入 MCP 配置文件失败: {}", path.display()))?;
    Ok(())
}

/// 从指定 JSON 配置文件中移除 `mcpServers["agy-route"]`（同时清理旧 `agy-switch`，保留全部其他字段与服务器）。
pub fn remove_mcp_entry_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("读取 MCP 配置文件失败: {}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    let mut root: Value = serde_json::from_str(trimmed)
        .with_context(|| format!("解析 MCP 配置文件 JSON 失败: {}", path.display()))?;
    let removed = root
        .as_object_mut()
        .and_then(|o| o.get_mut("mcpServers"))
        .and_then(|s| s.as_object_mut())
        .map(|s| {
            let r1 = s.remove(MCP_SERVER_NAME).is_some();
            let r2 = s.remove(LEGACY_MCP_SERVER_NAME).is_some();
            r1 || r2
        })
        .unwrap_or(false);
    if removed {
        let serialized = serde_json::to_string_pretty(&root)?;
        atomic_write(&path.to_path_buf(), serialized.as_bytes())?;
    }
    Ok(removed)
}

/// 将 `[mcp_servers.agy-route]` 无损写入 Codex CLI `config.toml`（通过 `toml_edit` AST 编辑，完整保留注释、行内备注与其余全部表段；首次修改自动留存 `.agy-route.bak`）。
pub fn upsert_codex_toml_entry_at(path: &Path, cli_exe: &Path) -> Result<()> {
    let existing = if path.exists() {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("读取 Codex 配置文件失败: {}", path.display()))?;
        let bak = PathBuf::from(format!("{}.agy-route.bak", path.display()));
        if !bak.exists() {
            let _ = std::fs::write(&bak, &raw);
        }
        raw
    } else {
        String::new()
    };

    let cleaned_input = existing.trim_start_matches('\u{feff}');
    let mut doc = if cleaned_input.trim().is_empty() {
        toml_edit::DocumentMut::new()
    } else {
        cleaned_input
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("解析 Codex TOML 配置失败: {}", path.display()))?
    };

    if !doc.contains_key("mcp_servers") {
        let mut servers_tbl = toml_edit::Table::new();
        servers_tbl.set_implicit(true);
        doc["mcp_servers"] = toml_edit::Item::Table(servers_tbl);
    }
    let servers = doc["mcp_servers"]
        .as_table_like_mut()
        .ok_or_else(|| anyhow!("Codex 配置中的 mcp_servers 不是有效的 TOML 表"))?;

    let mut entry = toml_edit::Table::new();
    let fwd = cli_exe.display().to_string().replace('\\', "/");
    entry["command"] = toml_edit::value(fwd);
    let mut args = toml_edit::Array::new();
    args.push("mcp");
    entry["args"] = toml_edit::value(args);
    servers.remove(LEGACY_MCP_SERVER_NAME);
    servers.insert(MCP_SERVER_NAME, toml_edit::Item::Table(entry));

    let rendered = doc.to_string();
    rendered
        .parse::<toml_edit::DocumentMut>()
        .context("生成的 Codex TOML 校验失败，已中止写入")?;
    atomic_write(&path.to_path_buf(), rendered.as_bytes())
        .with_context(|| format!("写入 Codex 配置文件失败: {}", path.display()))?;
    Ok(())
}

/// 从 Codex CLI `config.toml` 无损移除 `[mcp_servers.agy-route]` 段（同时清理旧 `agy-switch`，保留其余全部配置与行内注释）。
pub fn remove_codex_toml_entry_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("读取 Codex 配置文件失败: {}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    if trimmed.trim().is_empty() {
        return Ok(false);
    }
    let mut doc = trimmed
        .parse::<toml_edit::DocumentMut>()
        .with_context(|| format!("解析 Codex TOML 配置失败: {}", path.display()))?;
    let removed = doc
        .get_mut("mcp_servers")
        .and_then(|item| item.as_table_like_mut())
        .map(|tbl| {
            let r1 = tbl.remove(MCP_SERVER_NAME).is_some();
            let r2 = tbl.remove(LEGACY_MCP_SERVER_NAME).is_some();
            r1 || r2
        })
        .unwrap_or(false);
    if removed {
        let rendered = doc.to_string();
        rendered
            .parse::<toml_edit::DocumentMut>()
            .context("移除后的 Codex TOML 校验失败，已中止写入")?;
        atomic_write(&path.to_path_buf(), rendered.as_bytes())?;
    }
    Ok(removed)
}

/// 安装到目标客户端（`"antigravity"` | `"claude"` | `"codex"`）。
pub fn install_mcp_to_client(target: &str) -> Result<String> {
    let cli_exe = resolve_cli_binary_path()?;
    match target.trim().to_ascii_lowercase().as_str() {
        "antigravity" | "agy" => {
            let path = antigravity_mcp_config_path()?;
            upsert_mcp_entry_at(&path, &cli_exe)?;
            Ok(format!("已写入 Antigravity MCP 配置：{}", path.display()))
        }
        "claude" | "claude-code" => {
            let path = claude_mcp_config_path()?;
            upsert_mcp_entry_at(&path, &cli_exe)?;
            Ok(format!("已写入 Claude Code MCP 配置：{}", path.display()))
        }
        "codex" => {
            let path = codex_mcp_config_path()?;
            upsert_codex_toml_entry_at(&path, &cli_exe)?;
            Ok(format!("已写入 Codex CLI MCP 配置：{}", path.display()))
        }
        other => anyhow::bail!("未知目标客户端: {other}（支持 antigravity / claude / codex）"),
    }
}

/// 从目标客户端移除（`"antigravity"` | `"claude"` | `"codex"`）。
pub fn uninstall_mcp_from_client(target: &str) -> Result<String> {
    match target.trim().to_ascii_lowercase().as_str() {
        "antigravity" | "agy" => {
            let path = antigravity_mcp_config_path()?;
            if remove_mcp_entry_at(&path)? {
                Ok("已从 Antigravity 移除 agy-route MCP 配置".into())
            } else {
                Ok("Antigravity 中未配置 agy-route MCP，无需移除".into())
            }
        }
        "claude" | "claude-code" => {
            let path = claude_mcp_config_path()?;
            if remove_mcp_entry_at(&path)? {
                Ok("已从 Claude Code 移除 agy-route MCP 配置".into())
            } else {
                Ok("Claude Code 中未配置 agy-route MCP，无需移除".into())
            }
        }
        "codex" => {
            let path = codex_mcp_config_path()?;
            if remove_codex_toml_entry_at(&path)? {
                Ok("已从 Codex CLI 移除 agy-route MCP 配置".into())
            } else {
                Ok("Codex CLI 中未配置 agy-route MCP，无需移除".into())
            }
        }
        other => anyhow::bail!("未知目标客户端: {other}（支持 antigravity / claude / codex）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_and_remove_mcp_entry_preserves_existing_servers_and_creates_backup() {
        let dir = std::env::temp_dir().join(format!("agy-mcp-cfg-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg = dir.join("mcp_config.json");
        let bak = PathBuf::from(format!("{}.agy-route.bak", cfg.display()));
        let _ = std::fs::remove_file(&cfg);
        let _ = std::fs::remove_file(&bak);

        let initial = r#"{"otherField":123,"mcpServers":{"existing":{"command":"demo.exe","args":[]}}}"#;
        std::fs::write(&cfg, initial).unwrap();

        let cli_exe = PathBuf::from(r"C:\Tools\agy-route-cli.exe");
        upsert_mcp_entry_at(&cfg, &cli_exe).unwrap();

        assert!(bak.exists());
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), initial);

        let after: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(after["otherField"], 123);
        assert_eq!(after["mcpServers"]["existing"]["command"], "demo.exe");
        assert_eq!(
            after["mcpServers"]["agy-route"]["command"],
            r"C:\Tools\agy-route-cli.exe"
        );
        assert_eq!(after["mcpServers"]["agy-route"]["args"], json!(["mcp"]));

        assert!(remove_mcp_entry_at(&cfg).unwrap());
        let after_rm: Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(after_rm["mcpServers"].get("agy-route").is_none());
        assert_eq!(after_rm["mcpServers"]["existing"]["command"], "demo.exe");

        let _ = std::fs::remove_file(&cfg);
        let _ = std::fs::remove_file(&bak);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn codex_toml_upsert_and_remove_preserves_other_sections() {
        let dir = std::env::temp_dir().join(format!("agy-codex-toml-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg = dir.join("config.toml");
        let bak = PathBuf::from(format!("{}.agy-route.bak", cfg.display()));
        let _ = std::fs::remove_file(&cfg);
        let _ = std::fs::remove_file(&bak);

        let initial = "\u{feff}model = \"gpt-5\"\n\n[mcp_servers.agy-switch] # old comment\ncommand = \"old.exe\"\nargs = [\"mcp\"]\n\n[mcp_servers.other] # preserve this server!\ncommand = \"other.exe\"\nargs = []\n";
        std::fs::write(&cfg, initial).unwrap();

        let cli_exe = PathBuf::from(r"C:\Tools\agy-route-cli.exe");
        upsert_codex_toml_entry_at(&cfg, &cli_exe).unwrap();

        assert!(bak.exists());
        let after = std::fs::read_to_string(&cfg).unwrap();
        assert!(after.contains("[mcp_servers.other] # preserve this server!"));
        assert!(after.contains("command = \"other.exe\""));
        assert!(after.contains("C:/Tools/agy-route-cli.exe"));
        assert!(!after.contains("mcp_servers.agy-switch"));
        assert!(after.parse::<toml_edit::DocumentMut>().is_ok());
        assert_eq!(
            read_installed_codex_entry(&cfg).as_deref(),
            Some("C:/Tools/agy-route-cli.exe")
        );

        assert!(remove_codex_toml_entry_at(&cfg).unwrap());
        let after_rm = std::fs::read_to_string(&cfg).unwrap();
        assert!(after_rm.contains("[mcp_servers.other] # preserve this server!"));
        assert!(after_rm.contains("command = \"other.exe\""));
        assert!(!after_rm.contains("agy-route"));
        assert!(!after_rm.contains("agy-switch"));
        assert!(after_rm.parse::<toml_edit::DocumentMut>().is_ok());

        let _ = std::fs::remove_file(&cfg);
        let _ = std::fs::remove_file(&bak);
        let _ = std::fs::remove_dir(&dir);
    }
}
