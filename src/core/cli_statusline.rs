//! Antigravity CLI (`agy`) 原生 `statusLine` 实时遥测状态栏引擎。
//!
//! - 遵循官方文档 `https://antigravity.google/docs/cli/statusline.md` 协议：
//!   `agy` 每次状态变更时通过 `stdin` 传入会话 JSON，读取 `stdout` 的 ANSI 多行输出渲染于输入框下方。
//! - 零外部依赖、无 Tokio 同步快速路径，单次调用耗时 <5ms，绝不阻塞终端或触发超时禁用。
//! - 支持：上下文进度条（含缓存命中率）、增量生成速度（tok/s）、5H/周剩余额度与重置倒计时、
//!   当前账号档位与专属隔离出口、实时会话费用、自适应终端宽度，以及一键无损写入 `~/.gemini/antigravity-cli/settings.json`。

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::cli_style::{Theme, truncate_plain, visible_width};
use crate::core::cli_shims::resolve_cli_binary_path;
use crate::core::models::{AppSettings, QuotaSnapshot};
use crate::core::storage::Store;
use crate::core::switcher::detect_active_system_state;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct SpeedCache {
    conversation_id: String,
    last_ts_ms: u64,
    last_total_out: u64,
    turn_start_ms: u64,
    turn_start_out: u64,
    was_working: bool,
    last_tps: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct LocalEnrichment {
    pub account_email: Option<String>,
    pub tier_label: Option<String>,
    pub proxy_name: Option<String>,
    pub proxy_port: Option<u16>,
    pub fallback_gemini: Option<(i32, i32)>,
    pub fallback_claude: Option<(i32, i32)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StatuslineConfigStatus {
    pub settings_path: String,
    pub configured: bool,
    pub enabled: bool,
    pub stack_with_default: bool,
    pub command: Option<String>,
    pub points_to_current_cli: bool,
    pub expected_command: String,
}

/// 定位 `~/.gemini/antigravity-cli/settings.json`。
pub fn agy_cli_settings_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("无法定位用户主目录")?;
    Ok(home.join(".gemini").join("antigravity-cli").join("settings.json"))
}

/// 生成写入 `settings.json` 的 `statusLine.command` 字符串。
pub fn expected_statusline_command() -> Result<String> {
    let exe = resolve_cli_binary_path()?;
    Ok(format_statusline_command(&exe))
}

pub fn format_statusline_command(cli_exe: &Path) -> String {
    let raw = cli_exe.display().to_string();
    #[cfg(windows)]
    {
        // Windows 上 Go 的 exec.Command("cmd", "/c", cmd) 会将双引号转义为 \"，导致 cmd.exe 报找不到命令；
        // 因此必须输出不含双引号的命令字符串：无空格直接裸路径，含空格优先转 8.3 短路径，再回退 PATH shim。
        if !raw.contains(' ') && !raw.contains('\t') {
            return format!("{raw} statusline");
        }
        if let Some(short) = windows_short_path(cli_exe) {
            if !short.contains(' ') && !short.contains('\t') {
                return format!("{short} statusline");
            }
        }
        "agy-route-cli statusline".to_string()
    }
    #[cfg(not(windows))]
    {
        format!("\"{raw}\" statusline")
    }
}

#[cfg(windows)]
fn windows_short_path(path: &Path) -> Option<String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetShortPathNameW(
            lpsz_long_path: *const u16,
            lpsz_short_path: *mut u16,
            cch_buffer: u32,
        ) -> u32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let needed = unsafe { GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize];
    let len = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed) };
    if len == 0 || len >= needed {
        return None;
    }
    buf.truncate(len as usize);
    let os = std::ffi::OsString::from_wide(&buf);
    Some(os.to_string_lossy().into_owned())
}

/// 探查当前 `~/.gemini/antigravity-cli/settings.json` 中的 `statusLine` 配置状态。
pub fn inspect_statusline_config() -> Result<StatuslineConfigStatus> {
    let path = agy_cli_settings_path()?;
    let expected = expected_statusline_command()?;
    inspect_statusline_config_at(&path, &expected)
}

pub fn inspect_statusline_config_at(
    settings_path: &Path,
    expected_command: &str,
) -> Result<StatuslineConfigStatus> {
    let mut configured = false;
    let mut enabled = false;
    let mut stack_with_default = false;
    let mut command: Option<String> = None;

    if let Ok(raw) = std::fs::read_to_string(settings_path) {
        if let Ok(Value::Object(root)) = serde_json::from_str::<Value>(&raw) {
            if let Some(Value::Object(sl)) = root.get("statusLine") {
                command = sl
                    .get("command")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                configured = command.is_some();
                enabled = configured && sl.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                stack_with_default = sl
                    .get("stack_with_default")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            }
        }
    }

    let points_to_current_cli = command
        .as_deref()
        .is_some_and(|c| c.eq_ignore_ascii_case(expected_command));

    Ok(StatuslineConfigStatus {
        settings_path: settings_path.display().to_string(),
        configured,
        enabled,
        stack_with_default,
        command,
        points_to_current_cli,
        expected_command: expected_command.to_string(),
    })
}

/// 无损安装 `statusLine` 配置至 `~/.gemini/antigravity-cli/settings.json`（保留现有所有字段）。
pub fn install_statusline_config(stack_with_default: bool) -> Result<StatuslineConfigStatus> {
    let path = agy_cli_settings_path()?;
    let expected = expected_statusline_command()?;
    install_statusline_config_at(&path, &expected, stack_with_default)
}

pub fn install_statusline_config_at(
    settings_path: &Path,
    command: &str,
    stack_with_default: bool,
) -> Result<StatuslineConfigStatus> {
    if let Some(parent) = settings_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("创建配置目录失败: {}", parent.display()))?;
    }

    let mut root: Map<String, Value> = if settings_path.exists() {
        let raw = std::fs::read_to_string(settings_path)
            .with_context(|| format!("读取现有配置失败: {}", settings_path.display()))?;
        if raw.trim().is_empty() {
            Map::new()
        } else {
            match serde_json::from_str::<Value>(&raw)
                .with_context(|| format!("解析 JSON 失败: {}", settings_path.display()))?
            {
                Value::Object(m) => m,
                _ => anyhow::bail!("现有 settings.json 根节点不是 JSON 对象"),
            }
        }
    } else {
        Map::new()
    };

    let mut sl = Map::new();
    sl.insert("type".into(), Value::String("command".into()));
    sl.insert("command".into(), Value::String(command.to_string()));
    sl.insert("enabled".into(), Value::Bool(true));
    if stack_with_default {
        sl.insert("stack_with_default".into(), Value::Bool(true));
    }
    root.insert("statusLine".into(), Value::Object(sl));

    write_json_atomic(settings_path, &Value::Object(root))?;
    inspect_statusline_config_at(settings_path, command)
}

/// 从 `~/.gemini/antigravity-cli/settings.json` 移除 `statusLine` 配置（恢复 `agy` 默认状态栏）。
pub fn uninstall_statusline_config() -> Result<StatuslineConfigStatus> {
    let path = agy_cli_settings_path()?;
    let expected = expected_statusline_command()?;
    uninstall_statusline_config_at(&path, &expected)
}

pub fn uninstall_statusline_config_at(
    settings_path: &Path,
    expected_command: &str,
) -> Result<StatuslineConfigStatus> {
    if settings_path.exists() {
        let raw = std::fs::read_to_string(settings_path)
            .with_context(|| format!("读取现有配置失败: {}", settings_path.display()))?;
        if !raw.trim().is_empty() {
            if let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(&raw) {
                if root.remove("statusLine").is_some() {
                    write_json_atomic(settings_path, &Value::Object(root))?;
                }
            }
        }
    }
    inspect_statusline_config_at(settings_path, expected_command)
}

fn write_json_atomic(path: &Path, val: &Value) -> Result<()> {
    let serialized = serde_json::to_string_pretty(val)? + "\n";
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, serialized.as_bytes())
        .with_context(|| format!("写入临时配置失败: {}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        // Windows 上目标已存在时 rename 可能失败，回退为直接覆盖并清理临时文件
        let _ = std::fs::write(path, serialized.as_bytes())
            .with_context(|| format!("覆写配置失败 ({e}): {}", path.display()))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

/// 同步快速路径：直接从 `stdin` 读取 `agy` 传入的 JSON，渲染 2 行彩色状态栏到 `stdout`。
/// 始终返回 0（即使解析或读库异常也降级输出），避免触发 `agy` 的连续失败禁用机制。
pub fn run_statusline_from_stdin() -> i32 {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let payload: Value = serde_json::from_str(&input).unwrap_or(Value::Null);

    let now_ms = now_unix_ms();
    let conv_id = payload
        .get("conversation_id")
        .or_else(|| payload.get("session_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let tps = update_speed_tracker(&payload, now_ms, &speed_cache_path_for(conv_id));
    let local = load_local_enrichment(payload.get("email").and_then(|v| v.as_str()));

    // `agy` 期望 stdout 携带 ANSI 色彩（管道读出后在 TUI 渲染），仅在显式 NO_COLOR 时关闭
    let theme = Theme {
        color: std::env::var_os("NO_COLOR").is_none(),
    };
    let output = render_statusline(&payload, &local, tps, theme);
    print!("{output}");
    0
}

/// 渲染本地演示预览（复用真实活跃账号与专属出口）。
pub fn render_preview(theme: Theme) -> String {
    let local = load_local_enrichment(None);
    let email = local
        .account_email
        .clone()
        .unwrap_or_else(|| "developer@example.com".into());
    let tier = local.tier_label.clone().unwrap_or_else(|| "PRO".into());
    let (g5, gw) = local.fallback_gemini.unwrap_or((45, 86));
    let (c5, cw) = local.fallback_claude.unwrap_or((100, 100));

    let sample = serde_json::json!({
        "conversation_id": "preview-demo",
        "model": {
            "id": "Gemini 4 Argon (Medium)",
            "display_name": "Gemini 4 Argon (Medium)",
            "effort": "medium"
        },
        "context_window": {
            "total_input_tokens": 148200,
            "total_output_tokens": 12480,
            "context_window_size": 1048576,
            "used_percentage": 38.4,
            "remaining_percentage": 61.6,
            "current_usage": {
                "input_tokens": 24100,
                "output_tokens": 1280,
                "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": 378500
            }
        },
        "quota": {
            "gemini-5h": { "remaining_fraction": (g5 as f64) / 100.0, "reset_in_seconds": 7800 },
            "gemini-weekly": { "remaining_fraction": (gw as f64) / 100.0, "reset_in_seconds": 412000 },
            "claude-5h": { "remaining_fraction": (c5 as f64) / 100.0 },
            "claude-weekly": { "remaining_fraction": (cw as f64) / 100.0 }
        },
        "agent_state": "working",
        "email": email,
        "plan_tier": tier,
        "terminal_width": 116,
        "cost": { "total_usd": 0.42 }
    });
    render_statusline(&sample, &local, Some(84.2), theme)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fnv1a_64_hex(s: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn speed_cache_path_for(conv_id: &str) -> PathBuf {
    let trimmed = conv_id.trim();
    if trimmed.is_empty() {
        std::env::temp_dir().join("agy-route-statusline-speed.json")
    } else {
        std::env::temp_dir().join(format!("agy-route-sl-speed-{}.json", fnv1a_64_hex(trimmed)))
    }
}

/// 基于 `conversation_id` + `total_output_tokens` 增量计时估算实时生成速度（tok/s）。
fn update_speed_tracker(payload: &Value, now_ms: u64, cache_path: &Path) -> Option<f64> {
    let conv_id = payload
        .get("conversation_id")
        .or_else(|| payload.get("session_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if conv_id.is_empty() {
        return None;
    }

    let cw = payload.get("context_window");
    let total_out = cw
        .and_then(|c| c.get("total_output_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let agent_state = payload
        .get("agent_state")
        .and_then(|v| v.as_str())
        .unwrap_or("idle");
    let is_working = matches!(agent_state, "working" | "streaming");

    let prev: Option<SpeedCache> = std::fs::read_to_string(cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok());

    let mut state = match prev {
        Some(p) if p.conversation_id == conv_id => p,
        _ => SpeedCache {
            conversation_id: conv_id.to_string(),
            last_ts_ms: now_ms,
            last_total_out: total_out,
            turn_start_ms: now_ms,
            turn_start_out: total_out,
            was_working: is_working,
            last_tps: None,
        },
    };

    if is_working && !state.was_working {
        state.turn_start_ms = now_ms;
        state.turn_start_out = total_out;
    }

    if total_out > state.last_total_out {
        let delta_tok = total_out - state.last_total_out;
        let delta_ms = now_ms.saturating_sub(state.last_ts_ms);
        if (150..=60_000).contains(&delta_ms) {
            let inst = delta_tok as f64 / (delta_ms as f64 / 1000.0);
            let turn_rate = if now_ms > state.turn_start_ms && total_out > state.turn_start_out {
                let t_ms = (now_ms - state.turn_start_ms).max(150);
                Some((total_out - state.turn_start_out) as f64 / (t_ms as f64 / 1000.0))
            } else {
                None
            };
            let blended = match (state.last_tps, turn_rate) {
                (Some(prev_t), Some(tr)) => inst * 0.45 + tr * 0.35 + prev_t * 0.20,
                (Some(prev_t), None) => inst * 0.65 + prev_t * 0.35,
                (None, Some(tr)) => inst * 0.55 + tr * 0.45,
                (None, None) => inst,
            }
            .clamp(0.5, 999.0);
            state.last_tps = Some(blended);
        }
        state.last_ts_ms = now_ms;
        state.last_total_out = total_out;
    } else if total_out < state.last_total_out {
        // 新对话或重置
        state.last_ts_ms = now_ms;
        state.last_total_out = total_out;
        state.turn_start_ms = now_ms;
        state.turn_start_out = total_out;
        state.last_tps = None;
    }

    state.was_working = is_working;
    if let Ok(raw) = serde_json::to_string(&state) {
        let tmp = cache_path.with_extension(format!("json.tmp.{}", std::process::id()));
        if std::fs::write(&tmp, raw.as_bytes()).is_ok() {
            if std::fs::rename(&tmp, cache_path).is_err() {
                let _ = std::fs::write(cache_path, raw.as_bytes());
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
    state.last_tps
}

/// 从 `agy-route` 本地库纯只读轻量补充当前账号绑定出口与兜底配额（零写锁、零 DPAPI 解密、任何错误静默降级）。
fn load_local_enrichment(hint_email: Option<&str>) -> LocalEnrichment {
    let email = hint_email
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| detect_active_system_state(&AppSettings::default()).0);

    let Some(ref em) = email else {
        return LocalEnrichment::default();
    };
    let Some((acc_email, quota, proxy_info)) = Store::read_statusline_account_info_fast(em) else {
        return LocalEnrichment {
            account_email: email,
            ..Default::default()
        };
    };

    let tier_label = quota
        .as_ref()
        .and_then(|q| q.subscription_tier.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());
    let (g, c) = extract_local_quota_from_snapshot(quota.as_ref());

    LocalEnrichment {
        account_email: Some(acc_email),
        tier_label,
        proxy_name: proxy_info.as_ref().map(|(n, _)| n.clone()),
        proxy_port: proxy_info.as_ref().map(|(_, p)| *p),
        fallback_gemini: g,
        fallback_claude: c,
    }
}

fn extract_local_quota_from_snapshot(
    quota: Option<&QuotaSnapshot>,
) -> (Option<(i32, i32)>, Option<(i32, i32)>) {
    let Some(q) = quota else {
        return (None, None);
    };
    let mut gemini: Option<(Option<i32>, Option<i32>)> = None;
    let mut claude: Option<(Option<i32>, Option<i32>)> = None;
    for g in &q.quota_groups {
        let ids = g
            .buckets
            .iter()
            .map(|b| b.bucket_id.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let key = crate::core::autoswitch::quota_group_key(&g.display_name, &ids);
        let slot = match key.as_str() {
            "gemini" => &mut gemini,
            "claude" => &mut claude,
            _ => continue,
        };
        let entry = slot.get_or_insert((None, None));
        for b in &g.buckets {
            let pct = (b.remaining_fraction * 100.0).round().clamp(0.0, 100.0) as i32;
            let is_weekly = b.window.eq_ignore_ascii_case("weekly")
                || b.bucket_id.to_ascii_lowercase().contains("weekly");
            if is_weekly {
                entry.1 = Some(entry.1.map_or(pct, |cur| cur.min(pct)));
            } else {
                entry.0 = Some(entry.0.map_or(pct, |cur| cur.min(pct)));
            }
        }
    }
    let flatten = |opt: Option<(Option<i32>, Option<i32>)>| -> Option<(i32, i32)> {
        let (h5, wk) = opt?;
        match (h5, wk) {
            (Some(a), Some(b)) => Some((a, b)),
            (Some(a), None) => Some((a, a)),
            (None, Some(b)) => Some((b, b)),
            (None, None) => None,
        }
    };
    (flatten(gemini), flatten(claude))
}

fn format_compact_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        let m = n as f64 / 1_000_000.0;
        if (m - m.round()).abs() < 0.05 {
            format!("{}M", m.round() as u64)
        } else {
            format!("{m:.1}M")
        }
    } else if n >= 1_000 {
        let k = n as f64 / 1_000.0;
        if k >= 100.0 {
            format!("{}k", k.round() as u64)
        } else {
            format!("{k:.1}k")
        }
    } else {
        n.to_string()
    }
}

fn format_compact_countdown(secs: u64) -> String {
    if secs < 60 {
        return format!("{secs}s");
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m");
    }
    let hours = mins / 60;
    let rem_m = mins % 60;
    if hours < 24 {
        if rem_m == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h{rem_m:02}m")
        }
    } else {
        let days = hours / 24;
        let rem_h = hours % 24;
        if rem_h == 0 {
            format!("{days}d")
        } else {
            format!("{days}d{rem_h}h")
        }
    }
}

#[derive(Default)]
struct QuotaGroupBrief {
    h5_pct: Option<i32>,
    h5_reset: Option<u64>,
    wk_pct: Option<i32>,
    wk_reset: Option<u64>,
}

fn parse_stdin_quota(payload: &Value) -> BTreeMap<&'static str, QuotaGroupBrief> {
    let mut map: BTreeMap<&'static str, QuotaGroupBrief> = BTreeMap::new();
    let Some(Value::Object(qobj)) = payload.get("quota") else {
        return map;
    };
    for (bucket_id, val) in qobj {
        if val.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        let Some(frac) = val.get("remaining_fraction").and_then(|v| v.as_f64()) else {
            continue;
        };
        let pct = (frac * 100.0).round().clamp(0.0, 100.0) as i32;
        let reset = val.get("reset_in_seconds").and_then(|v| v.as_u64());
        let lower = bucket_id.to_ascii_lowercase();
        let group = if lower.contains("claude") || lower.contains("gpt") || lower.contains("anthropic") {
            "claude"
        } else if lower.contains("gemini") || lower.contains("argon") || lower.contains("neon") || lower.contains("carbon") {
            "gemini"
        } else {
            continue;
        };
        let entry = map.entry(group).or_default();
        let is_weekly = lower.contains("weekly") || lower.contains("week") || lower.contains("7d");
        if is_weekly {
            if entry.wk_pct.is_none_or(|cur| pct < cur) {
                entry.wk_pct = Some(pct);
                entry.wk_reset = reset;
            }
        } else if entry.h5_pct.is_none_or(|cur| pct < cur) {
            entry.h5_pct = Some(pct);
            entry.h5_reset = reset;
        }
    }
    map
}

fn paint_pct(pct: i32, theme: Theme) -> String {
    let s = format!("{pct}%");
    if pct >= 50 {
        theme.green(&s)
    } else if pct >= 15 {
        theme.yellow(&s)
    } else {
        theme.bold_red(&s)
    }
}

/// 纯函数：将 `agy` JSON + 本地增强数据 + 实时速度渲染为 2 行自适应 ANSI 状态栏。
pub fn render_statusline(
    payload: &Value,
    local: &LocalEnrichment,
    tps: Option<f64>,
    theme: Theme,
) -> String {
    let width = payload
        .get("terminal_width")
        .and_then(|v| v.as_u64())
        .map(|w| w as usize)
        .filter(|&w| w >= 40)
        .unwrap_or(110);
    let compact = width < 88;
    let sep = format!(" {} ", theme.dim("│"));

    // ── 第 1 行：状态 │ 模型 │ 上下文进度条 │ 速度 tok/s │ 费用 ──
    let mut line1: Vec<String> = Vec::new();

    let state = payload
        .get("agent_state")
        .and_then(|v| v.as_str())
        .unwrap_or("idle");
    let state_pill = match state {
        "working" | "streaming" => theme.bold_cyan("◉ WORKING"),
        "tool_use" => theme.yellow("⚙ TOOL"),
        "reviewing" => theme.bold_yellow("▲ REVIEW"),
        "authenticating" | "initializing" => theme.dim("◌ INIT"),
        "error" => theme.bold_red("✖ ERROR"),
        _ => theme.green("● READY"),
    };
    line1.push(state_pill);

    let model_name = payload
        .get("model")
        .and_then(|m| m.get("display_name").or_else(|| m.get("id")))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if !model_name.is_empty() {
        let shown = if compact {
            truncate_plain(model_name, 22)
        } else {
            truncate_plain(model_name, 30)
        };
        line1.push(theme.bold(&shown));
    }

    // 上下文占用进度条 + 缓存命中率
    if let Some(cw) = payload.get("context_window") {
        let max_ctx = cw
            .get("context_window_size")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cur_in = cw
            .pointer("/current_usage/input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cur_cache_read = cw
            .pointer("/current_usage/cache_read_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cur_cache_create = cw
            .pointer("/current_usage/cache_creation_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cur_ctx_tokens = cur_in + cur_cache_read + cur_cache_create;

        let used_pct = cw
            .get("used_percentage")
            .and_then(|v| v.as_f64())
            .or_else(|| {
                if max_ctx > 0 && cur_ctx_tokens > 0 {
                    Some((cur_ctx_tokens as f64 / max_ctx as f64) * 100.0)
                } else {
                    None
                }
            })
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);

        let bar_slots: usize = if compact { 6 } else { 8 };
        let filled = ((used_pct / 100.0) * bar_slots as f64).round() as usize;
        let filled = filled.min(bar_slots);
        let filled_str = "█".repeat(filled);
        let empty_str = "░".repeat(bar_slots - filled);
        let bar_colored = if used_pct >= 80.0 {
            format!("{}{}", theme.bold_red(&filled_str), theme.dim(&empty_str))
        } else if used_pct >= 60.0 {
            format!("{}{}", theme.yellow(&filled_str), theme.dim(&empty_str))
        } else {
            format!("{}{}", theme.green(&filled_str), theme.dim(&empty_str))
        };
        let pct_str = format!("{:.0}%", used_pct);
        let pct_colored = if used_pct >= 80.0 {
            theme.bold_red(&pct_str)
        } else if used_pct >= 60.0 {
            theme.yellow(&pct_str)
        } else {
            theme.green(&pct_str)
        };

        let ctx_detail = if max_ctx > 0 {
            let eff_tok = if cur_ctx_tokens > 0 {
                cur_ctx_tokens
            } else {
                ((used_pct / 100.0) * max_ctx as f64).round() as u64
            };
            let cache_part = if !compact && cur_cache_read > 0 && (cur_in + cur_cache_read) > 0 {
                let hit = ((cur_cache_read as f64 / (cur_in + cur_cache_read) as f64) * 100.0)
                    .round() as u64;
                format!(" · {hit}% cache")
            } else {
                String::new()
            };
            format!(
                " {}",
                theme.dim(&format!(
                    "({}/{}{cache_part})",
                    format_compact_tokens(eff_tok),
                    format_compact_tokens(max_ctx)
                ))
            )
        } else {
            String::new()
        };

        line1.push(format!(
            "{} {bar_colored} {pct_colored}{ctx_detail}",
            theme.dim("CTX")
        ));
    }

    // 实时速度 tok/s
    if let Some(speed) = tps.filter(|v| v.is_finite() && *v >= 0.5) {
        let speed_txt = if speed >= 100.0 {
            format!("⚡ {:.0} tok/s", speed)
        } else {
            format!("⚡ {:.1} tok/s", speed)
        };
        line1.push(if matches!(state, "working" | "streaming") {
            theme.cyan(&speed_txt)
        } else {
            theme.dim(&speed_txt)
        });
    }

    // 会话估算费用
    if let Some(usd) = payload.pointer("/cost/total_usd").and_then(|v| v.as_f64()) {
        if usd >= 0.005 {
            line1.push(theme.dim(&format!("${usd:.2}")));
        }
    }

    // ── 第 2 行：账号与出口 │ 5H/周剩余额度 │ 活跃任务/子智能体 ──
    let mut line2: Vec<String> = Vec::new();

    let raw_email = payload
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or(local.account_email.as_deref());
    let raw_tier = payload
        .get("plan_tier")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_ascii_uppercase())
        .or_else(|| local.tier_label.clone());

    if let Some(em) = raw_email {
        let short_em = if compact {
            em.split('@').next().unwrap_or(em)
        } else {
            em
        };
        let tier_badge = raw_tier
            .as_deref()
            .filter(|t| !t.eq_ignore_ascii_case("UNKNOWN"))
            .map(|t| format!(" {}", theme.bold_cyan(&format!("[{t}]"))))
            .unwrap_or_default();
        let proxy_part = match local.proxy_name.as_deref() {
            Some(pn) => format!(" {} {}", theme.dim("→"), theme.green(pn)),
            None => String::new(),
        };
        line2.push(format!(
            "{} {}{tier_badge}{proxy_part}",
            theme.bold_cyan("★"),
            short_em
        ));
    }

    // 额度解析：优先 agy stdin 实时 quota，缺失时回退本地账号库
    let mut qmap = parse_stdin_quota(payload);
    if !qmap.contains_key("gemini") {
        if let Some((h5, wk)) = local.fallback_gemini {
            qmap.insert(
                "gemini",
                QuotaGroupBrief {
                    h5_pct: Some(h5),
                    h5_reset: None,
                    wk_pct: Some(wk),
                    wk_reset: None,
                },
            );
        }
    }
    if !qmap.contains_key("claude") {
        if let Some((h5, wk)) = local.fallback_claude {
            qmap.insert(
                "claude",
                QuotaGroupBrief {
                    h5_pct: Some(h5),
                    h5_reset: None,
                    wk_pct: Some(wk),
                    wk_reset: None,
                },
            );
        }
    }

    let prefer_claude = model_name.to_ascii_lowercase().contains("claude")
        || model_name.to_ascii_lowercase().contains("opus")
        || model_name.to_ascii_lowercase().contains("sonnet");
    let group_order: [&str; 2] = if prefer_claude {
        ["claude", "gemini"]
    } else {
        ["gemini", "claude"]
    };

    let mut quota_parts: Vec<String> = Vec::new();
    for (idx, gkey) in group_order.iter().enumerate() {
        if compact && idx > 0 {
            break;
        }
        let Some(gb) = qmap.get(gkey) else {
            continue;
        };
        let label = if *gkey == "claude" { "Claude" } else { "Gemini" };
        let mut sub_bits = Vec::new();
        if let Some(h5) = gb.h5_pct {
            let cd = gb
                .h5_reset
                .filter(|&s| s > 0 && h5 < 60 && !compact)
                .map(|s| format!(" {}", theme.dim(&format!("({})", format_compact_countdown(s)))))
                .unwrap_or_default();
            sub_bits.push(format!("{} {}{cd}", theme.dim("5H"), paint_pct(h5, theme)));
        }
        if let Some(wk) = gb.wk_pct {
            let cd = gb
                .wk_reset
                .filter(|&s| s > 0 && wk < 40 && !compact)
                .map(|s| format!(" {}", theme.dim(&format!("({})", format_compact_countdown(s)))))
                .unwrap_or_default();
            sub_bits.push(format!("{} {}{cd}", theme.dim("周"), paint_pct(wk, theme)));
        }
        if !sub_bits.is_empty() {
            quota_parts.push(format!(
                "{} {}",
                theme.bold(label),
                sub_bits.join(&format!(" {}", theme.dim("· ")))
            ));
        }
    }
    if !quota_parts.is_empty() {
        line2.push(quota_parts.join(&sep));
    }

    // 活跃子智能体 / 后台任务计数（仅 >0 时显示）
    let running_subs = payload
        .get("subagents")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|s| s.get("status").and_then(|v| v.as_str()) == Some("running"))
                .count()
        })
        .unwrap_or(0);
    let task_cnt = payload
        .get("task_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    if running_subs > 0 || task_cnt > 0 {
        let mut meta = Vec::new();
        if running_subs > 0 {
            meta.push(format!("{running_subs} 子代理"));
        }
        if task_cnt > 0 {
            meta.push(format!("{task_cnt} 任务"));
        }
        line2.push(theme.yellow(&format!("⚙ {}", meta.join(" · "))));
    }

    // 控制行宽避免在超窄终端折行闪烁
    let fit_line = |parts: Vec<String>| -> String {
        let mut joined = parts.join(&sep);
        if visible_width(&joined) > width && parts.len() > 2 {
            // 逐步丢弃尾部次要段，保证核心段不被生硬截断 ANSI
            let mut kept = parts;
            while kept.len() > 2 && visible_width(&kept.join(&sep)) > width {
                kept.pop();
            }
            joined = kept.join(&sep);
        }
        joined
    };

    let l1 = fit_line(line1);
    let l2 = fit_line(line2);
    if l2.is_empty() {
        format!("{l1}\n")
    } else {
        format!("{l1}\n{l2}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_statusline_shows_context_speed_quota_and_proxy() {
        let payload = serde_json::json!({
            "model": { "display_name": "Gemini 4 Argon (Medium)" },
            "context_window": {
                "context_window_size": 1048576,
                "used_percentage": 42.0,
                "current_usage": {
                    "input_tokens": 20000,
                    "cache_read_input_tokens": 380000
                }
            },
            "quota": {
                "gemini-5h": { "remaining_fraction": 0.45, "reset_in_seconds": 7200 },
                "gemini-weekly": { "remaining_fraction": 0.86 }
            },
            "agent_state": "working",
            "email": "alice@gmail.com",
            "plan_tier": "Pro",
            "terminal_width": 120,
            "cost": { "total_usd": 0.35 }
        });
        let local = LocalEnrichment {
            proxy_name: Some("us-node-1".into()),
            ..Default::default()
        };
        let rendered = render_statusline(&payload, &local, Some(82.5), Theme::plain());
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("WORKING"));
        assert!(lines[0].contains("Gemini 4 Argon"));
        assert!(lines[0].contains("CTX"));
        assert!(lines[0].contains("42%"));
        assert!(lines[0].contains("95% cache"));
        assert!(lines[0].contains("82.5 tok/s"));
        assert!(lines[0].contains("$0.35"));
        assert!(lines[1].contains("alice@gmail.com"));
        assert!(lines[1].contains("us-node-1"));
        assert!(lines[1].contains("45%"));
        assert!(lines[1].contains("86%"));
    }

    #[test]
    fn speed_tracker_computes_tps_and_persists_across_idle() {
        let tmp = std::env::temp_dir().join(format!("agy-sl-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&tmp);

        let p1 = serde_json::json!({
            "conversation_id": "conv-1",
            "agent_state": "working",
            "context_window": { "total_output_tokens": 100 }
        });
        assert_eq!(update_speed_tracker(&p1, 10_000, &tmp), None);

        let p2 = serde_json::json!({
            "conversation_id": "conv-1",
            "agent_state": "working",
            "context_window": { "total_output_tokens": 260 }
        });
        let tps = update_speed_tracker(&p2, 12_000, &tmp).expect("expected speed");
        assert!((tps - 80.0).abs() < 1.0, "got {tps}");

        let p3 = serde_json::json!({
            "conversation_id": "conv-1",
            "agent_state": "idle",
            "context_window": { "total_output_tokens": 260 }
        });
        let idle_tps = update_speed_tracker(&p3, 15_000, &tmp).expect("retained on idle");
        assert!((idle_tps - 80.0).abs() < 1.0);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn install_and_uninstall_preserve_other_settings_keys() {
        let tmp = std::env::temp_dir().join(format!(
            "agy-sl-settings-test-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(
            &tmp,
            r#"{"model": "Gemini 4 Argon (Medium)", "trustedWorkspaces": ["E:\\demo"]}"#,
        )
        .unwrap();

        let cmd = format_statusline_command(Path::new(r"E:\bin\agy-route-cli.exe"));
        #[cfg(windows)]
        assert!(!cmd.contains('"'), "Windows command must not contain quotes: {cmd}");
        let st = install_statusline_config_at(&tmp, &cmd, false).unwrap();
        assert!(st.configured);
        assert!(st.enabled);
        assert!(st.points_to_current_cli);

        let after: Value = serde_json::from_str(&std::fs::read_to_string(&tmp).unwrap()).unwrap();
        assert_eq!(after["model"], "Gemini 4 Argon (Medium)");
        assert_eq!(after["trustedWorkspaces"][0], "E:\\demo");
        assert_eq!(after["statusLine"]["command"], cmd);

        let st2 = uninstall_statusline_config_at(&tmp, &cmd).unwrap();
        assert!(!st2.configured);
        let after2: Value = serde_json::from_str(&std::fs::read_to_string(&tmp).unwrap()).unwrap();
        assert_eq!(after2["model"], "Gemini 4 Argon (Medium)");
        assert!(after2.get("statusLine").is_none());

        let _ = std::fs::remove_file(&tmp);
    }
}
