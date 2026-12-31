//! 固定刷新周额（周额窗口唤醒锚定）：
//!
//! Antigravity 的周限额（7 天滚动窗口）在重置归位为 100% 后，若长期没有发生一次推理调用，
//! 新的 7 天倒计时不会启动，会导致下次周额刷新时间不断往后延。
//! 本模块提供纯函数调度与资格判断（**默认关闭**，需用户在 UI 显式开启并知晓风控提示）：
//! - 严格跳过禁用、封禁、待验证、地区受限、组织受限及出口异常账号；
//! - 支持「周额重置且未使用时自动唤醒（`on_reset`）」「每周固定时间点锚定（`weekly`）」「两者结合（`both`）」；
//! - 单号 20 小时冷却、同代理出口 60 分钟互斥冷却、按账号哈希分散在 3 小时执行窗内，以及按 ISO 周槽位去重；
//! - 状态独立持久化至 SQLite `app_settings["weekly_anchor_state"]`，重启不重复触发。

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};

use crate::core::models::{AccountRecord, AppSettings, ProxyNode, QuotaBucket, QuotaGroup, QuotaSnapshot};

pub const WEEKLY_ANCHOR_STATE_KEY: &str = "weekly_anchor_state";
/// 同一账号两次自动唤醒之间的最小冷却间隔（秒，默认 20 小时，防重复触发）。
pub const WEEKLY_ANCHOR_COOLDOWN_SECS: i64 = 20 * 3600;
/// 共享同一代理出口的任意两个账号之间的最小唤醒间隔（秒，默认 60 分钟，防同 IP 多号关联）。
pub const SAME_PROXY_COOLDOWN_SECS: i64 = 60 * 60;
/// 每周固定时刻的账号哈希分散窗口（分钟，默认 180 分钟 = 3 小时，避免多号整点齐射）。
pub const WEEKLY_ANCHOR_SLOT_WINDOW_MINS: u32 = 180;
/// 单号失败后的静默退避时间（秒，默认 60 分钟）。
pub const WEEKLY_ANCHOR_FAILURE_BACKOFF_SECS: i64 = 60 * 60;
/// 默认优先选用的最轻量 Gemini 4 Hydrogen (Low) 模型。
pub const DEFAULT_GEMINI_ANCHOR_MODEL: &str = "gemini-4-hydrogen-low";
/// 可选 3P/Claude 周额唤醒首选轻量模型。
pub const DEFAULT_CLAUDE_ANCHOR_MODEL: &str = "claude-sonnet-5-5-low";
/// 多账号手动触发时的随机错峰抖动范围（5 ~ 15 分钟）。
pub const ANCHOR_JITTER_MIN_SECS: u64 = 300;
pub const ANCHOR_JITTER_SPAN_SECS: u64 = 601;

const NATURAL_ANCHOR_PROMPTS: &[&str] = &[
    "In one short sentence, explain the difference between TCP and UDP.",
    "In one sentence, what is idempotency in HTTP APIs?",
    "In one brief sentence, why is WAL mode helpful in SQLite?",
    "Summarize the difference between a process and a thread in one sentence.",
    "In one short sentence, what does exponential backoff prevent?",
    "Give a one-sentence explanation of semantic versioning.",
    "In one sentence, what is the purpose of an HTTP 429 status code?",
    "Explain the difference between stack and heap memory in one brief sentence.",
    "In one short sentence, what does DNS caching improve?",
    "In one sentence, why should secrets not be passed on CLI arguments?",
    "Briefly explain what a hash collision is in one sentence.",
    "In one short sentence, what is the role of a reverse proxy?",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WeeklyAnchorAccountRecord {
    #[serde(default)]
    pub last_attempt_at: i64,
    #[serde(default)]
    pub last_success_at: Option<i64>,
    #[serde(default)]
    pub last_slot_key: Option<String>,
    #[serde(default)]
    pub last_result: String,
    #[serde(default)]
    pub last_reset_after: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WeeklyAnchorState {
    #[serde(default)]
    pub accounts: HashMap<String, WeeklyAnchorAccountRecord>,
    /// 按 `proxy_id` 记录该出口上次发起周额唤醒的时间戳（防同节点多号短时间连发）
    #[serde(default)]
    pub proxy_last_attempt_at: HashMap<String, i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeeklyAnchorCandidate {
    pub account_id: String,
    pub reason: &'static str,
    pub slot_key: Option<String>,
}

pub fn normalize_weekly_anchor_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "weekly" => "weekly",
        "both" => "both",
        _ => "on_reset",
    }
}

pub fn normalize_weekly_anchor_scope(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "starred" => "starred",
        "healthy" => "healthy",
        "non_banned" => "non_banned",
        _ => "paid",
    }
}

pub fn weekday_label(weekday: u8) -> &'static str {
    match weekday.clamp(1, 7) {
        1 => "周一",
        2 => "周二",
        3 => "周三",
        4 => "周四",
        5 => "周五",
        6 => "周六",
        _ => "周日",
    }
}

pub fn parse_hhmm(raw: &str) -> Option<(u32, u32)> {
    let trimmed = raw.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    let h = h_str.trim().parse::<u32>().ok()?;
    let m = m_str.trim().parse::<u32>().ok()?;
    if h <= 23 && m <= 59 {
        Some((h, m))
    } else {
        None
    }
}

pub fn normalize_hhmm(raw: &str) -> String {
    if let Some((h, m)) = parse_hhmm(raw) {
        format!("{h:02}:{m:02}")
    } else {
        "09:00".to_string()
    }
}

pub fn is_weekly_bucket(bucket: &QuotaBucket) -> bool {
    let w = bucket.window.to_ascii_lowercase();
    let id = bucket.bucket_id.to_ascii_lowercase();
    w.contains("week") || id.contains("week") || w.contains("7d") || id.contains("7d")
}

fn is_gemini_primary_group(g: &QuotaGroup) -> bool {
    let gn = g.display_name.to_ascii_lowercase();
    gn.contains("gemini")
        && !gn.contains("argon")
        && !gn.contains("carbon")
        && !gn.contains("claude")
        && !gn.contains("gpt")
        && !gn.contains("3p")
}

fn is_3p_group(g: &QuotaGroup) -> bool {
    let gn = g.display_name.to_ascii_lowercase();
    gn.contains("claude") || gn.contains("gpt") || gn.contains("3p")
}

fn bucket_is_reset_unstarted(b: &QuotaBucket, now_secs: i64) -> bool {
    if b.remaining_fraction < 0.99 {
        return false;
    }
    let rt = b.reset_time.trim();
    if rt.is_empty() || rt.starts_with("1970-01-01") {
        return true;
    }
    chrono::DateTime::parse_from_rfc3339(rt)
        .map(|dt| dt.timestamp() <= now_secs)
        .unwrap_or(false)
}

/// 检查账号的周额桶是否处于「已重置且尚未消耗（未开始新 7 天计时）」。
/// 返回 `(gemini_needs_anchor, three_p_needs_anchor)`。
pub fn inspect_weekly_buckets_need_anchor(
    quota: &QuotaSnapshot,
    now_secs: i64,
    include_3p: bool,
) -> (bool, bool) {
    let mut need_gemini = false;
    let mut need_3p = false;
    for g in &quota.quota_groups {
        if is_gemini_primary_group(g) {
            if g.buckets
                .iter()
                .any(|b| is_weekly_bucket(b) && bucket_is_reset_unstarted(b, now_secs))
            {
                need_gemini = true;
            }
        } else if include_3p && is_3p_group(g) {
            if g.buckets
                .iter()
                .any(|b| is_weekly_bucket(b) && bucket_is_reset_unstarted(b, now_secs))
            {
                need_3p = true;
            }
        }
    }
    (need_gemini, need_3p)
}

pub fn weekly_bucket_needs_anchor(quota: &QuotaSnapshot, now_secs: i64, include_3p: bool) -> bool {
    let (need_g, need_3p) = inspect_weekly_buckets_need_anchor(quota, now_secs, include_3p);
    need_g || need_3p
}

/// 提取当前周额桶最晚或主分组的 `reset_time` 文本（供日志与状态卡片核验是否已起算）。
pub fn extract_weekly_reset_summary(quota: &QuotaSnapshot) -> Option<String> {
    let mut parts = Vec::new();
    for g in &quota.quota_groups {
        let label = if is_gemini_primary_group(g) {
            "Gemini"
        } else if is_3p_group(g) {
            "3P"
        } else {
            continue;
        };
        if let Some(b) = g.buckets.iter().find(|b| is_weekly_bucket(b)) {
            let pct = (b.remaining_fraction.clamp(0.0, 1.0) * 100.0).round() as i32;
            let rt = b.reset_time.trim();
            if rt.is_empty() {
                parts.push(format!("{label} {pct}%（未起算）"));
            } else {
                parts.push(format!("{label} {pct}% 重置 {rt}"));
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

fn fnv1a_64(parts: &[&str]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for p in parts {
        for b in p.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        h ^= 0xFF;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// 按 `(account_id, iso_year, iso_week)` 计算确定性分散偏移（分钟），让多账号分散在 3 小时窗内且每周自然微移。
pub fn account_weekly_offset_mins(
    account_id: &str,
    iso_year: i32,
    iso_week: u32,
    spread_mins: u32,
) -> u32 {
    if spread_mins <= 1 {
        return 0;
    }
    let y = iso_year.to_string();
    let w = iso_week.to_string();
    (fnv1a_64(&[account_id, &y, &w]) % (spread_mins as u64)) as u32
}

/// 按账号与日期/周槽位从自然短提问池中挑选提问，消除全员固定 `"hi"` 合成文本特征。
pub fn pick_natural_anchor_prompt(account_id: &str, slot_or_day: &str) -> &'static str {
    let idx = (fnv1a_64(&[account_id, slot_or_day, "weekly-anchor"]) as usize)
        % NATURAL_ANCHOR_PROMPTS.len();
    NATURAL_ANCHOR_PROMPTS[idx]
}

/// 判断本机当前时刻是否落在**该账号专属分散后**的每周唤醒窗口 `[HH:MM + offset, HH:MM + 180min)` 内。
/// 若命中则返回 ISO 周槽位键（如 `"2026-W52"`），确保同一账号每周最多触发一次且不与同池其他账号齐射。
pub fn current_weekly_slot_key_for_account(
    account_id: &str,
    local_dt: DateTime<Local>,
    weekday: u8,
    hhmm: &str,
) -> Option<String> {
    let target_wd = weekday.clamp(1, 7) as u32;
    if local_dt.weekday().number_from_monday() != target_wd {
        return None;
    }
    let (th, tm) = parse_hhmm(hhmm).unwrap_or((9, 0));
    let base_mins = th * 60 + tm;
    let window_end = (base_mins + WEEKLY_ANCHOR_SLOT_WINDOW_MINS).min(24 * 60);
    let effective_spread = window_end.saturating_sub(base_mins).saturating_sub(10).max(1);
    let iso = local_dt.iso_week();
    let offset = account_weekly_offset_mins(account_id, iso.year(), iso.week(), effective_spread);
    let account_start = base_mins + offset;
    let cur_mins = local_dt.hour() * 60 + local_dt.minute();
    if cur_mins >= account_start && cur_mins < window_end {
        Some(format!("{}-W{:02}", iso.year(), iso.week()))
    } else {
        None
    }
}

/// 为需唤醒的周额分组选择最轻量且该账号实际可用的模型 ID。
/// - Gemini 优先 `gemini-4-hydrogen-low`（其次任意 `gemini*hydrogen*low*` / `gemini*hydrogen*`），绝不退回旧 `flash-lite`；
/// - 3P 仅在账号 `models` 列表中确有 Claude 模型时才返回（优先 `claude-sonnet-5-5-low` → `haiku` → `sonnet*low` → `sonnet` → 任意 `claude`）。
pub fn pick_anchor_models(
    quota: Option<&QuotaSnapshot>,
    need_gemini: bool,
    need_3p: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let models = quota.map(|q| q.models.as_slice()).unwrap_or(&[]);

    if need_gemini {
        let gemini_pick = models
            .iter()
            .map(|m| m.name.as_str())
            .find(|n| n.eq_ignore_ascii_case(DEFAULT_GEMINI_ANCHOR_MODEL))
            .or_else(|| {
                models.iter().map(|m| m.name.as_str()).find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("gemini") && l.contains("hydrogen") && l.contains("low")
                })
            })
            .or_else(|| {
                models.iter().map(|m| m.name.as_str()).find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("gemini") && l.contains("hydrogen")
                })
            })
            .unwrap_or(DEFAULT_GEMINI_ANCHOR_MODEL);
        out.push(gemini_pick.to_string());
    }

    if need_3p {
        let claude_pick = models
            .iter()
            .map(|m| m.name.as_str())
            .find(|n| n.eq_ignore_ascii_case(DEFAULT_CLAUDE_ANCHOR_MODEL))
            .or_else(|| {
                models.iter().map(|m| m.name.as_str()).find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("claude") && l.contains("haiku")
                })
            })
            .or_else(|| {
                models.iter().map(|m| m.name.as_str()).find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("claude") && l.contains("sonnet") && l.contains("low")
                })
            })
            .or_else(|| {
                models.iter().map(|m| m.name.as_str()).find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.starts_with("claude") && l.contains("sonnet")
                })
            })
            .or_else(|| {
                models
                    .iter()
                    .map(|m| m.name.as_str())
                    .find(|n| n.to_ascii_lowercase().starts_with("claude"))
            });
        if let Some(m) = claude_pick {
            if !out.iter().any(|x| x.eq_ignore_ascii_case(m)) {
                out.push(m.to_string());
            }
        }
    }

    out
}

fn is_paid_tier(acc: &AccountRecord) -> bool {
    matches!(acc.tier_label(), "PRO" | "ULTRA")
}

/// 纯函数筛选当前应进入「固定刷新周额」唤醒队列的账号。
/// 即使 `force_all == true`（手动点击「立即检查并唤醒」），也严格过滤禁用、异常、无健康隔离出口账号。
#[allow(clippy::too_many_arguments)]
pub fn select_weekly_anchor_candidates(
    accounts: &[AccountRecord],
    proxies: &[ProxyNode],
    settings: &AppSettings,
    state: &WeeklyAnchorState,
    now_secs: i64,
    local_dt: DateTime<Local>,
    backoff_until: &HashMap<String, i64>,
    force_all: bool,
) -> Vec<WeeklyAnchorCandidate> {
    if !force_all && !settings.weekly_anchor_enabled {
        return Vec::new();
    }

    let mode = normalize_weekly_anchor_mode(&settings.weekly_anchor_mode);
    let scope = normalize_weekly_anchor_scope(&settings.weekly_anchor_scope);
    let include_3p = settings.weekly_anchor_include_3p;

    let proxy_map: HashMap<&str, &ProxyNode> =
        proxies.iter().map(|p| (p.id.as_str(), p)).collect();

    let mut ranked: Vec<(i64, WeeklyAnchorCandidate)> = Vec::new();
    for acc in accounts {
        if acc.disabled {
            continue;
        }
        // 严格过滤封禁、需验证、地区受限、组织受限或 IDE 不可用账号
        if let Some(ref q) = acc.quota {
            if q.has_ide_issue() {
                continue;
            }
        }
        // 必须绑定已启用且未送中的隔离出口（Fail-Closed）
        let Some(proxy_id) = acc.bound_proxy_id.as_deref() else {
            continue;
        };
        let Some(proxy) = proxy_map.get(proxy_id) else {
            continue;
        };
        if !proxy.enabled || proxy.hk_redirected == Some(true) {
            continue;
        }
        // 作用域过滤
        let in_scope = match scope {
            "paid" => is_paid_tier(acc),
            "starred" => acc.starred,
            "healthy" => acc.quota.as_ref().is_some_and(|q| !q.has_ide_issue()),
            _ => true,
        };
        if !in_scope {
            continue;
        }

        if !force_all && backoff_until.get(&acc.id).copied().unwrap_or(0) > now_secs {
            continue;
        }

        // 同代理出口强冷却：避免共用同一 IP 的多个账号短时间连发
        if !force_all {
            if let Some(&last_px) = state.proxy_last_attempt_at.get(proxy_id) {
                if last_px > 0 && now_secs.saturating_sub(last_px) < SAME_PROXY_COOLDOWN_SECS {
                    continue;
                }
            }
        }

        let slot_key = if matches!(mode, "weekly" | "both") {
            current_weekly_slot_key_for_account(
                &acc.id,
                local_dt,
                settings.weekly_anchor_weekday,
                &settings.weekly_anchor_time,
            )
        } else {
            None
        };

        let prev = state.accounts.get(&acc.id);
        let reason_opt = if force_all {
            if let Some(ref q) = acc.quota {
                if weekly_bucket_needs_anchor(q, now_secs, include_3p) {
                    Some(("manual", slot_key.clone()))
                } else if slot_key.is_some() && matches!(mode, "weekly" | "both") {
                    Some(("manual", slot_key.clone()))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            // 自动模式单号冷却保护
            if let Some(p) = prev {
                if p.last_attempt_at > 0
                    && now_secs.saturating_sub(p.last_attempt_at) < WEEKLY_ANCHOR_COOLDOWN_SECS
                {
                    continue;
                }
            }

            let schedule_due = slot_key.as_deref().is_some_and(|sk| {
                prev.and_then(|p| p.last_slot_key.as_deref()) != Some(sk)
            });
            let reset_due = matches!(mode, "on_reset" | "both")
                && acc
                    .quota
                    .as_ref()
                    .is_some_and(|q| weekly_bucket_needs_anchor(q, now_secs, include_3p));

            if schedule_due && matches!(mode, "weekly" | "both") {
                Some(("schedule", slot_key.clone()))
            } else if reset_due {
                Some(("reset", slot_key.clone()))
            } else {
                None
            }
        };

        if let Some((reason, sk)) = reason_opt {
            let last_ts = prev.map(|p| p.last_attempt_at).unwrap_or(0);
            ranked.push((
                last_ts,
                WeeklyAnchorCandidate {
                    account_id: acc.id.clone(),
                    reason,
                    slot_key: sk,
                },
            ));
        }
    }
    // 最久未唤醒优先（LRU）
    ranked.sort_by_key(|(ts, c)| (*ts, c.account_id.clone()));
    let mut out: Vec<WeeklyAnchorCandidate> = ranked.into_iter().map(|(_, c)| c).collect();
    // 自动模式每轮最多唤醒 1 个账号，彻底拉平多账号触发节奏
    if !force_all && out.len() > 1 {
        out.truncate(1);
    }
    out
}

/// 供设置页状态栏展示的汇总：`(已记录账号数, 最近一次尝试时间戳, 最近一次结果摘要)`。
pub fn summarize_weekly_anchor_state(
    state: &WeeklyAnchorState,
) -> (usize, Option<i64>, Option<String>) {
    let mut latest: Option<&WeeklyAnchorAccountRecord> = None;
    for rec in state.accounts.values() {
        if rec.last_attempt_at > latest.map(|x| x.last_attempt_at).unwrap_or(0) {
            latest = Some(rec);
        }
    }
    match latest {
        Some(r) => (
            state.accounts.len(),
            Some(r.last_attempt_at),
            if r.last_result.trim().is_empty() {
                None
            } else {
                Some(r.last_result.clone())
            },
        ),
        None => (0, None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{BridgeMode, DeviceProfile, ModelQuota, OAuthToken};
    use chrono::TimeZone;

    fn mk_proxy(id: &str, enabled: bool, hk: Option<bool>) -> ProxyNode {
        ProxyNode {
            id: id.into(),
            name: id.into(),
            local_port: 10910,
            upstream_url: "socks5://127.0.0.1:1080".into(),
            local_hop: None,
            prefer_ipv6_local_dns: false,
            nature: String::new(),
            enabled,
            bridge_mode: BridgeMode::Managed,
            external_port: None,
            country_code: None,
            isp: None,
            external_relay: None,
            source: "manual".into(),
            last_egress_ip: None,
            last_latency_ms: None,
            hk_redirected: hk,
            last_checked_at: None,
            last_error: None,
            notes: String::new(),
        }
    }

    fn mk_acc(id: &str, tier: &str, starred: bool, weekly_frac: f64, reset_time: &str) -> AccountRecord {
        AccountRecord {
            id: id.into(),
            email: format!("{id}@example.com"),
            name: None,
            token: OAuthToken {
                access_token: "at".into(),
                refresh_token: "rt".into(),
                expiry_timestamp: 0,
                id_token: None,
                project_id: Some("proj".into()),
                oauth_client_key: None,
            },
            bound_proxy_id: Some("p1".into()),
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: Some(QuotaSnapshot {
                subscription_tier: Some(tier.into()),
                models: vec![
                    ModelQuota {
                        name: "gemini-4-hydrogen-low".into(),
                        percentage: 100,
                        reset_time: String::new(),
                        display_name: Some("Gemini Hydrogen (Low)".into()),
                    },
                    ModelQuota {
                        name: "claude-sonnet-5-5-low".into(),
                        percentage: 100,
                        reset_time: String::new(),
                        display_name: Some("Claude Sonnet 5.5 (Low)".into()),
                    },
                ],
                quota_groups: vec![
                    QuotaGroup {
                        display_name: "Gemini Models".into(),
                        description: None,
                        buckets: vec![QuotaBucket {
                            bucket_id: "gemini-weekly".into(),
                            window: "weekly".into(),
                            remaining_fraction: weekly_frac,
                            reset_time: reset_time.into(),
                            display_name: None,
                        }],
                    },
                    QuotaGroup {
                        display_name: "Claude and GPT".into(),
                        description: None,
                        buckets: vec![QuotaBucket {
                            bucket_id: "claude-weekly".into(),
                            window: "weekly".into(),
                            remaining_fraction: 1.0,
                            reset_time: String::new(),
                            display_name: None,
                        }],
                    },
                ],
                fetched_at: 1_700_000_000,
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            created_at: 1,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred,
        }
    }

    #[test]
    fn disabled_by_default_and_skips_unsafe_accounts() {
        let now = 1_766_451_600i64; // 2025-12-23
        let dt = Local.timestamp_opt(now, 0).unwrap();
        let settings = AppSettings::default();
        assert!(!settings.weekly_anchor_enabled);
        let acc = mk_acc("a1", "PRO", true, 1.0, "");
        let proxies = vec![mk_proxy("p1", true, Some(false))];
        let empty = WeeklyAnchorState::default();
        assert!(
            select_weekly_anchor_candidates(&[acc], &proxies, &settings, &empty, now, dt, &HashMap::new(), false)
                .is_empty()
        );
    }

    #[test]
    fn on_reset_triggers_only_when_weekly_unstarted_and_respects_cooldown() {
        let now = 1_766_451_600i64;
        let dt = Local.timestamp_opt(now, 0).unwrap();
        let mut settings = AppSettings::default();
        settings.weekly_anchor_enabled = true;
        settings.weekly_anchor_mode = "on_reset".into();
        settings.weekly_anchor_scope = "paid".into();

        let a_reset = mk_acc("reset", "PRO", false, 1.0, "");
        let a_expired = mk_acc("exp", "ULTRA", false, 1.0, "2020-01-01T00:00:00Z");
        let a_active = mk_acc("active", "PRO", false, 0.85, "2099-01-01T00:00:00Z");
        let a_free = mk_acc("free", "FREE", true, 1.0, "");
        let a_cool = mk_acc("cool", "PRO", false, 1.0, "");
        let proxies = vec![mk_proxy("p1", true, Some(false))];
        let mut state = WeeklyAnchorState::default();
        state.accounts.insert(
            "cool".into(),
            WeeklyAnchorAccountRecord {
                last_attempt_at: now - 3600,
                ..Default::default()
            },
        );

        let picks = select_weekly_anchor_candidates(
            &[a_reset, a_expired, a_active, a_free, a_cool],
            &proxies,
            &settings,
            &state,
            now,
            dt,
            &HashMap::new(),
            false,
        );
        let ids: Vec<&str> = picks.iter().map(|c| c.account_id.as_str()).collect();
        // 自动模式每轮最多唤醒 1 个最久未触发账号，防止多号同时触发
        assert_eq!(ids.len(), 1);
        assert!(matches!(ids[0], "reset" | "exp"));

        // 同代理出口 60 分钟冷却拦截其他共享该出口的账号
        let mut px_cool = WeeklyAnchorState::default();
        px_cool.proxy_last_attempt_at.insert("p1".into(), now - 600);
        let blocked = select_weekly_anchor_candidates(
            &[mk_acc("reset2", "PRO", false, 1.0, "")],
            &proxies,
            &settings,
            &px_cool,
            now,
            dt,
            &HashMap::new(),
            false,
        );
        assert!(blocked.is_empty());
    }

    #[test]
    fn weekly_slot_key_spreads_accounts_dedups_iso_week_and_respects_hk_block() {
        // 2026-12-21 is Monday; offset for "a1" inside 3h window [09:00, 12:00)
        let off = account_weekly_offset_mins("a1", 2026, 52, 170);
        let mon_hit_min = 9 * 60 + off;
        let mon_hit = Local
            .with_ymd_and_hms(2026, 12, 21, mon_hit_min / 60, mon_hit_min % 60, 0)
            .unwrap();
        let mon_1200 = Local.with_ymd_and_hms(2026, 12, 21, 12, 0, 0).unwrap();
        let tue_hit = Local
            .with_ymd_and_hms(2026, 12, 22, mon_hit_min / 60, mon_hit_min % 60, 0)
            .unwrap();

        let slot = current_weekly_slot_key_for_account("a1", mon_hit, 1, "09:00").unwrap();
        assert!(current_weekly_slot_key_for_account("a1", mon_1200, 1, "09:00").is_none());
        assert!(current_weekly_slot_key_for_account("a1", tue_hit, 1, "09:00").is_none());
        if off > 1 {
            let mon_before = Local.with_ymd_and_hms(2026, 12, 21, 9, 0, 0).unwrap();
            assert!(current_weekly_slot_key_for_account("a1", mon_before, 1, "09:00").is_none());
        }

        let mut settings = AppSettings::default();
        settings.weekly_anchor_enabled = true;
        settings.weekly_anchor_mode = "weekly".into();
        settings.weekly_anchor_weekday = 1;
        settings.weekly_anchor_time = "09:00".into();

        let acc = mk_acc("a1", "PRO", false, 0.70, "2026-12-25T00:00:00Z");
        let hk_proxy = vec![mk_proxy("p1", true, Some(true))];
        let ok_proxy = vec![mk_proxy("p1", true, Some(false))];

        assert!(
            select_weekly_anchor_candidates(
                std::slice::from_ref(&acc),
                &hk_proxy,
                &settings,
                &WeeklyAnchorState::default(),
                mon_hit.timestamp(),
                mon_hit,
                &HashMap::new(),
                false,
            )
            .is_empty()
        );

        let picks = select_weekly_anchor_candidates(
            std::slice::from_ref(&acc),
            &ok_proxy,
            &settings,
            &WeeklyAnchorState::default(),
            mon_hit.timestamp(),
            mon_hit,
            &HashMap::new(),
            false,
        );
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].reason, "schedule");
        assert_eq!(picks[0].slot_key.as_deref(), Some(slot.as_str()));

        let mut done_state = WeeklyAnchorState::default();
        done_state.accounts.insert(
            "a1".into(),
            WeeklyAnchorAccountRecord {
                last_attempt_at: mon_hit.timestamp() - 30 * 3600,
                last_slot_key: Some(slot),
                ..Default::default()
            },
        );
        assert!(
            select_weekly_anchor_candidates(
                &[acc],
                &ok_proxy,
                &settings,
                &done_state,
                mon_hit.timestamp(),
                mon_hit,
                &HashMap::new(),
                false,
            )
            .is_empty()
        );
    }

    #[test]
    fn pick_anchor_models_and_prompts_use_hydrogen_low_and_vary() {
        let acc = mk_acc("a1", "PRO", false, 1.0, "");
        assert_eq!(
            pick_anchor_models(acc.quota.as_ref(), true, false),
            vec!["gemini-4-hydrogen-low".to_string()]
        );
        assert_eq!(
            pick_anchor_models(acc.quota.as_ref(), true, true),
            vec![
                "gemini-4-hydrogen-low".to_string(),
                "claude-sonnet-5-5-low".to_string(),
            ]
        );
        let p = pick_natural_anchor_prompt("a1", "2026-W52");
        assert!(!p.eq_ignore_ascii_case("hi"));
        assert!(NATURAL_ANCHOR_PROMPTS.contains(&p));
    }
}
