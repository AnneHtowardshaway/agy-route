//! 接力持棒编排层：把 `bridge_relay` 的纯逻辑与本机存储、Native Host、账号库串起来，
//! 供 GUI 守护进程（对账循环 + 命令）与 `agy-route-cli bridge relay` 共用。
//!
//! 并发约束：进程内通过全局 `RELAY_LOCK` 串行；跨进程（GUI 与 CLI 同时操作）依赖
//! `phase=switching` 守卫（对账遇到进行中的换棒会跳过）与上游 `policy.save` 的 revision 乐观锁。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use tokio::sync::Mutex;

use crate::core::bridge_relay::{
    self, AUTO_TRIGGER_STREAK, NativeHost, RealNativeHost, RelayConfig, RelayState, RelaySummary,
    SwitchReason,
};
use crate::core::gemini_bridge::resolve_gemini_bridge_state_dir;
use crate::core::models::{AccountRecord, AppSettings};
use crate::core::storage::Store;

static RELAY_LOCK: Mutex<()> = Mutex::const_new(());

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn relay_config(settings: &AppSettings) -> RelayConfig {
    RelayConfig {
        observer_read: settings.gemini_bridge_relay_observer_read.clone(),
        cooldown_secs: i64::from(settings.gemini_bridge_relay_cooldown_minutes) * 60,
    }
}

/// 账号在列表中的序号（与 `agy-route-cli list` 的 `#` 一致，从 1 开始）。
pub fn account_index(accounts: &[AccountRecord], account_id: &str) -> Option<usize> {
    accounts
        .iter()
        .position(|a| a.id == account_id)
        .map(|i| i + 1)
}

/// 按「序号 / 账号 ID / 邮箱 / 别名」解析账号。
pub fn resolve_account<'a>(accounts: &'a [AccountRecord], key: &str) -> Result<&'a AccountRecord> {
    let k = key.trim().trim_start_matches('#');
    if let Ok(n) = k.parse::<usize>()
        && n >= 1
        && n <= accounts.len()
    {
        return Ok(&accounts[n - 1]);
    }
    accounts
        .iter()
        .find(|a| {
            a.id == k
                || a.email.eq_ignore_ascii_case(k)
                || (!a.cli_alias.is_empty() && a.cli_alias == k)
        })
        .ok_or_else(|| anyhow!("未找到账号：{key}"))
}

/// 进程内运行态（对账防抖计数、最近打开网页记录、展示用存活连接）。
#[derive(Default)]
pub struct RelayRuntime {
    inner: Mutex<RuntimeInner>,
}

#[derive(Default)]
struct RuntimeInner {
    streak: Option<(String, u32)>,
    last_unmapped: Vec<String>,
    recent_opens: Vec<(String, i64)>,
    live: HashSet<String>,
    unmapped: Vec<String>,
    service_ready: bool,
    last_reconcile_at: i64,
}

impl RelayRuntime {
    /// 记录用户刚为某账号打开了 Gemini 网页（时间窗兜底归属依据）。
    pub async fn note_web_open(&self, account_id: &str) {
        let mut g = self.inner.lock().await;
        let t = now();
        g.recent_opens
            .retain(|(_, ts)| t - *ts <= bridge_relay::TIME_WINDOW_SECS);
        g.recent_opens.push((account_id.to_string(), t));
    }

    /// 生成展示摘要（只读存储，不调用 Native Host）。
    pub async fn summary(&self, store: &Store) -> RelaySummary {
        let settings = store.load_settings().unwrap_or_default();
        let state = store.load_relay_state().unwrap_or_default();
        let accounts = store.list_accounts().unwrap_or_default();
        let g = self.inner.lock().await;
        bridge_relay::build_summary(
            &state,
            settings.gemini_bridge_relay_enabled,
            settings.gemini_bridge_relay_auto_switch,
            &accounts,
            &g.live,
            &g.unmapped,
            g.service_ready,
            g.last_reconcile_at,
            now(),
        )
    }
}

fn persist_fn(store: &Store) -> impl FnMut(&RelayState) -> Result<()> + '_ {
    move |s: &RelayState| store.save_relay_state(s)
}

/// 重新识别连接 ↔ 账号映射（浏览记录 → 时间窗兜底）。返回 `(新归属数, 仍未归属的连接)`。
pub async fn redetect_links<H: NativeHost>(
    host: &H,
    store: &Store,
    state: &mut RelayState,
    recent_opens: &[(String, i64)],
) -> Result<(usize, Vec<String>)> {
    let view = bridge_relay::fetch_view(host).await?;
    if !view.service_ready {
        bail!("Gemini Bridge 服务未在线，无法识别连接");
    }
    let origin = view
        .origin
        .clone()
        .ok_or_else(|| anyhow!("Gemini Bridge 未返回隧道地址"))?;
    let tag = bridge_relay::origin_tag(&origin);
    if !state.origin_tag.is_empty() && state.origin_tag != tag {
        state.invalidate_for_origin_change(&tag);
    }
    state.origin_tag = tag.clone();
    let live = view.cids();
    let host_name = url::Url::parse(&origin)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let accounts = store.list_accounts().unwrap_or_default();
    let profiles: Vec<(String, PathBuf)> = accounts
        .iter()
        .filter_map(|a| {
            let dir = a.browser_profile_dir.as_deref()?.trim();
            (!dir.is_empty()).then(|| (a.id.clone(), PathBuf::from(dir)))
        })
        .collect();
    let state_dir = resolve_gemini_bridge_state_dir();
    let origin_c = origin.clone();
    let (owner_links, profile_clients) = tokio::task::spawn_blocking(move || {
        let owner = bridge_relay::read_owner_links(&state_dir, &origin_c).unwrap_or_default();
        let mut pc: HashMap<String, HashSet<String>> = HashMap::new();
        for (acc, dir) in profiles {
            if let Ok(set) = bridge_relay::read_profile_authorize_clients(&dir, &host_name)
                && !set.is_empty()
            {
                pc.insert(acc, set);
            }
        }
        (owner, pc)
    })
    .await
    .map_err(|e| anyhow!("识别任务异常：{e}"))?;
    let before: HashSet<String> = state.links.iter().map(|l| l.cid.clone()).collect();
    let (found, _) = bridge_relay::resolve_links_from_history(
        &owner_links,
        &profile_clients,
        &live,
        &tag,
        now(),
    );
    bridge_relay::merge_links(state, found, &live);
    let mut unresolved: Vec<String> = live
        .iter()
        .filter(|c| state.account_of(c).is_none())
        .cloned()
        .collect();
    unresolved.sort();
    if bridge_relay::bind_by_time_window(state, &unresolved, recent_opens, now()).is_some() {
        unresolved.retain(|c| state.account_of(c).is_none());
    }
    let added = state
        .links
        .iter()
        .filter(|l| !before.contains(&l.cid))
        .count();
    store.save_relay_state(state)?;
    Ok((added, unresolved))
}

/// 启用或关闭接力。
pub async fn set_enabled(store: &Store, runtime: &RelayRuntime, enabled: bool) -> Result<String> {
    let _guard = RELAY_LOCK.lock().await;
    let host = RealNativeHost;
    let mut settings = store.load_settings()?;
    let mut state = store.load_relay_state()?;
    if !enabled {
        if !settings.gemini_bridge_relay_enabled && state.pre_relay_snapshot.is_none() {
            return Ok("接力持棒本来就处于关闭状态".into());
        }
        let n = bridge_relay::restore_pre_relay(&host, &mut state).await?;
        store.save_relay_state(&state)?;
        settings.gemini_bridge_relay_enabled = false;
        store.save_settings(&settings)?;
        return Ok(format!("已关闭接力持棒，并按启用前快照还原 {n} 条策略"));
    }
    let snap = bridge_relay::capture_pre_relay_snapshot(&host, &mut state).await?;
    store.save_relay_state(&state)?;
    settings.gemini_bridge_relay_enabled = true;
    store.save_settings(&settings)?;
    let opens = runtime.inner.lock().await.recent_opens.clone();
    let (_, unresolved) = redetect_links(&host, store, &mut state, &opens).await?;
    let accounts = store.list_accounts().unwrap_or_default();
    let view = bridge_relay::fetch_view(&host).await?;
    let pick = if settings.gemini_bridge_relay_auto_switch {
        bridge_relay::rank_candidates(&accounts, &state, &view.cids(), None, now())
            .into_iter()
            .next()
    } else {
        None
    };
    let cfg = relay_config(&settings);
    let out = bridge_relay::switch_holder(
        &host,
        &mut state,
        pick.clone(),
        SwitchReason::Manual,
        &cfg,
        now(),
        persist_fn(store),
    )
    .await?;
    let holder_txt = match pick.as_deref().and_then(|id| account_index(&accounts, id)) {
        Some(idx) => format!("持棒账号 #{idx}"),
        None => "暂无可持棒账号（全员只读）".into(),
    };
    let unresolved_txt = if unresolved.is_empty() {
        String::new()
    } else {
        format!("；{} 条连接未归属（已按只读处理）", unresolved.len())
    };
    Ok(format!(
        "已开启接力持棒：{holder_txt}，下发 {} 条策略（启用前快照 {snap} 条）{unresolved_txt}",
        out.writes
    ))
}

/// 指定持棒账号；`None` 表示收回持棒、全员只读。会清除安全态与自动熔断（视为用户确认）。
pub async fn set_holder(
    store: &Store,
    target: Option<String>,
    reason: SwitchReason,
) -> Result<String> {
    let _guard = RELAY_LOCK.lock().await;
    let settings = store.load_settings()?;
    if !settings.gemini_bridge_relay_enabled {
        bail!("接力持棒尚未开启，请先执行 `bridge relay on` 或在 Web 桥接页打开开关");
    }
    let mut state = store.load_relay_state()?;
    state.safe_mode_reason = None;
    state.auto_paused_reason = None;
    let accounts = store.list_accounts().unwrap_or_default();
    let host = RealNativeHost;
    let cfg = relay_config(&settings);
    let out = bridge_relay::switch_holder(
        &host,
        &mut state,
        target.clone(),
        reason,
        &cfg,
        now(),
        persist_fn(store),
    )
    .await?;
    let mut msg = match target
        .as_deref()
        .and_then(|id| account_index(&accounts, id))
    {
        Some(idx) => format!("已交棒给 #{idx}（下发 {} 条策略）", out.writes),
        None => format!("已收回持棒，全员只读（下发 {} 条策略）", out.writes),
    };
    if out.active_calls > 0 {
        msg.push_str(&format!(
            "；注意：换棒前有 {} 个工具调用正在执行，已开始的调用不会被中断",
            out.active_calls
        ));
    }
    Ok(msg)
}

/// 「交给下一位」：当前持棒者进入冷却，按候选排序选出下一位。
pub async fn hand_to_next(store: &Store) -> Result<String> {
    let host = RealNativeHost;
    let state = store.load_relay_state()?;
    let accounts = store.list_accounts().unwrap_or_default();
    let view = bridge_relay::fetch_view(&host).await?;
    let next = bridge_relay::rank_candidates(
        &accounts,
        &state,
        &view.cids(),
        state.holder_account_id.as_deref(),
        now(),
    )
    .into_iter()
    .next()
    .ok_or_else(|| anyhow!("没有其他可持棒的候选账号（需已配对、未封禁、档位为 Ultra/Pro）"))?;
    set_holder(store, Some(next), SwitchReason::Next).await
}

/// 手动按连接标签尾号绑定账号。
pub async fn bind_link(store: &Store, tail: &str, account_key: &str) -> Result<String> {
    let _guard = RELAY_LOCK.lock().await;
    let accounts = store.list_accounts()?;
    let acc = resolve_account(&accounts, account_key)?;
    let host = RealNativeHost;
    let view = bridge_relay::fetch_view(&host).await?;
    let mut state = store.load_relay_state()?;
    if let Some(o) = view.origin.as_deref() {
        let tag = bridge_relay::origin_tag(o);
        if !state.origin_tag.is_empty() && state.origin_tag != tag {
            state.invalidate_for_origin_change(&tag);
        }
        state.origin_tag = tag;
    }
    let cid = bridge_relay::bind_manual(&mut state, &view.cids(), tail, &acc.id, now())?;
    store.save_relay_state(&state)?;
    let idx = account_index(&accounts, &acc.id).unwrap_or(0);
    Ok(format!(
        "已把连接 Gemini · {} 手动绑定到 #{idx}",
        bridge_relay::cid_tail(&cid)
    ))
}

/// 手动触发重新识别。
pub async fn redetect(store: &Store, runtime: &RelayRuntime) -> Result<String> {
    let _guard = RELAY_LOCK.lock().await;
    let host = RealNativeHost;
    let mut state = store.load_relay_state()?;
    let opens = runtime.inner.lock().await.recent_opens.clone();
    let (added, unresolved) = redetect_links(&host, store, &mut state, &opens).await?;
    Ok(if unresolved.is_empty() {
        format!("识别完成：新归属 {added} 条，全部连接均已归属")
    } else {
        let tails: Vec<&str> = unresolved
            .iter()
            .map(|c| bridge_relay::cid_tail(c))
            .collect();
        format!(
            "识别完成：新归属 {added} 条；仍有 {} 条未归属（{}），可用 `bridge relay bind <尾号> <序号>` 手动绑定",
            unresolved.len(),
            tails.join(", ")
        )
    })
}

/// 一次对账 tick 的结果（供守护进程决定是否提示）。
#[derive(Clone, Debug, Default)]
pub struct TickOutcome {
    pub writes: usize,
    pub notice: Option<String>,
    pub error: Option<String>,
}

/// 守护进程每 10 秒调用：对账 → 新连接识别 → 自动换棒判定。
pub async fn tick(store: &Store, runtime: &RelayRuntime) -> TickOutcome {
    let settings = store.load_settings().unwrap_or_default();
    if !settings.gemini_bridge_relay_enabled {
        let mut g = runtime.inner.lock().await;
        g.service_ready = false;
        g.streak = None;
        return TickOutcome::default();
    }
    let Ok(_guard) = RELAY_LOCK.try_lock() else {
        return TickOutcome::default();
    };
    let host = RealNativeHost;
    let cfg = relay_config(&settings);
    let mut state = store.load_relay_state().unwrap_or_default();
    let mut out = TickOutcome::default();
    let report =
        match bridge_relay::reconcile(&host, &mut state, &cfg, now(), persist_fn(store)).await {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("接力对账失败：{e:#}");
                state.last_error = Some(msg.clone());
                let _ = store.save_relay_state(&state);
                out.error = Some(msg);
                return out;
            }
        };
    out.writes = report.writes;
    {
        let mut g = runtime.inner.lock().await;
        g.service_ready = !report.offline;
        g.last_reconcile_at = now();
        if !report.offline {
            g.live = report.live_cids.clone();
            g.unmapped = report.unmapped_cids.clone();
        }
    }
    if report.offline || report.skipped_switching {
        return out;
    }
    if report.origin_changed {
        out.notice =
            Some("Web 桥接隧道地址已变化：接力映射已作废，请在各账号 Gemini 网页重新配对".into());
    }

    // 新出现的未归属连接：只在集合变化时读取一次浏览记录
    let unmapped_changed = {
        let mut g = runtime.inner.lock().await;
        let mut cur = report.unmapped_cids.clone();
        cur.sort();
        let changed = !cur.is_empty() && cur != g.last_unmapped;
        g.last_unmapped = cur;
        changed
    };
    if unmapped_changed {
        let opens = runtime.inner.lock().await.recent_opens.clone();
        if let Ok((added, left)) = redetect_links(&host, store, &mut state, &opens).await {
            let mut g = runtime.inner.lock().await;
            g.unmapped = left.clone();
            g.last_unmapped = left;
            if added > 0 {
                out.notice = Some(format!("接力：新识别 {added} 条连接的账号归属"));
            }
        }
    }

    // 自动换棒
    if !settings.gemini_bridge_relay_auto_switch || state.safe_mode_reason.is_some() {
        runtime.inner.lock().await.streak = None;
        return out;
    }
    let accounts = store.list_accounts().unwrap_or_default();
    let live = report.live_cids.clone();
    let t = now();
    let (reason, target) = match state.holder_account_id.as_deref() {
        None => {
            let Some(first) = bridge_relay::rank_candidates(&accounts, &state, &live, None, t)
                .into_iter()
                .next()
            else {
                return out;
            };
            ("无人持棒，自动选出首位候选".to_string(), Some(first))
        }
        Some(holder) => {
            let Some(why) = bridge_relay::holder_trigger(&state, &accounts, &live) else {
                runtime.inner.lock().await.streak = None;
                return out;
            };
            {
                let mut g = runtime.inner.lock().await;
                let n = match g.streak.as_ref() {
                    Some((r, n)) if *r == why => n + 1,
                    _ => 1,
                };
                g.streak = Some((why.clone(), n));
                if n < AUTO_TRIGGER_STREAK {
                    return out;
                }
            }
            let next = bridge_relay::rank_candidates(&accounts, &state, &live, Some(holder), t)
                .into_iter()
                .next();
            (why, next)
        }
    };
    if let Err(blocked) = bridge_relay::auto_guard(&state, t) {
        if blocked.contains("暂停") && state.auto_paused_reason.is_none() {
            state.auto_paused_reason = Some(blocked.clone());
            let _ = store.save_relay_state(&state);
            out.notice = Some(format!("接力：{blocked}"));
        }
        return out;
    }
    let res = bridge_relay::switch_holder(
        &host,
        &mut state,
        target.clone(),
        SwitchReason::Auto(reason.clone()),
        &cfg,
        t,
        persist_fn(store),
    )
    .await;
    runtime.inner.lock().await.streak = None;
    match res {
        Ok(_) => {
            let who = target
                .as_deref()
                .and_then(|id| account_index(&accounts, id))
                .map(|i| format!("#{i}"))
                .unwrap_or_else(|| "无（全员只读）".into());
            out.notice = Some(format!("接力自动换棒（{reason}）→ 持棒 {who}"));
        }
        Err(e) => out.error = Some(format!("接力自动换棒失败，已进入无人持棒安全态：{e:#}")),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_account_accepts_index_and_hash() {
        use crate::core::models::{DeviceProfile, OAuthToken};
        let mk = |id: &str| AccountRecord {
            id: id.into(),
            email: format!("{id}@example.invalid"),
            name: None,
            token: OAuthToken::default(),
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: 0,
            last_used_at: None,
            notes: String::new(),
            cli_alias: format!("al-{id}"),
            starred: false,
        };
        let accs = vec![mk("x1"), mk("x2")];
        assert_eq!(resolve_account(&accs, "2").unwrap().id, "x2");
        assert_eq!(resolve_account(&accs, "#1").unwrap().id, "x1");
        assert_eq!(resolve_account(&accs, "al-x2").unwrap().id, "x2");
        assert!(resolve_account(&accs, "9").is_err());
        assert_eq!(account_index(&accs, "x2"), Some(2));
    }
}
