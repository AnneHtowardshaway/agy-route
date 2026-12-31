//! Web 桥接多账号「接力持棒」（单写者强制，`BUG-P1-18` 阶段 1 / Plan 006）。
//!
//! 设计要点：
//! 1. **零上游补丁**：通过 Gemini Bridge Native Messaging `policy.save` 按 `连接 ID × 项目` 下发策略；
//!    持棒账号可写（写入/命令保持每次询问），其余全部只读（`command` 显式 deny，因上游缺省为 ask）。
//! 2. **Fail-Closed 换棒**：先落盘「无人持棒」意图 → 降级旧持棒并横扫其余连接 → 复核 → 再升级新持棒 → 复核；
//!    任一步失败都停在「无人持棒」，绝不出现两个持棒者。
//! 3. **客观映射**：Profile 浏览记录中的 `/authorize?client_id=` → `owner.sqlite3` 授权记录 → 连接 ID，
//!    全程只读、不记录邮箱，临时副本用完即删。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::core::models::AccountRecord;

/// `app_settings` 键值表中保存接力运行状态的键名（与用户设置 `main` 分离）。
pub const RELAY_STATE_KEY: &str = "bridge_relay_state";
/// 上游策略的五个基础权限键（`control_store.py:18`）。
pub const POLICY_KEYS: [&str; 5] = ["read", "write", "delete", "push", "power"];
/// `revision_conflict` 最多重读重试次数。
pub const MAX_SAVE_RETRIES: usize = 3;
/// 两次自动换棒最小间隔（秒）。
pub const AUTO_MIN_INTERVAL_SECS: i64 = 60;
/// 自动换棒熔断统计窗口（秒）与窗口内上限。
pub const AUTO_BURST_WINDOW_SECS: i64 = 600;
pub const AUTO_BURST_MAX: usize = 3;
/// 自动触发条件需连续成立的对账次数。
pub const AUTO_TRIGGER_STREAK: u32 = 2;
/// `phase=switching` 超过该秒数视为上次换棒中断（崩溃恢复）。
pub const SWITCH_STALE_SECS: i64 = 120;
/// 时间窗兜底归属的有效期（秒）。
pub const TIME_WINDOW_SECS: i64 = 600;

// ---------------------------------------------------------------------------
// 状态模型
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkSource {
    #[default]
    ProfileHistory,
    TimeWindow,
    Manual,
}

impl LinkSource {
    pub fn label(self) -> &'static str {
        match self {
            LinkSource::ProfileHistory => "浏览记录",
            LinkSource::TimeWindow => "推断",
            LinkSource::Manual => "手动",
        }
    }
}

/// 连接 ↔ 账号映射记录（按账号 ID 保存，不保存邮箱）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayLink {
    pub cid: String,
    pub account_id: String,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub origin_tag: String,
    #[serde(default)]
    pub source: LinkSource,
    #[serde(default)]
    pub bound_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolicySnapshotEntry {
    pub cid: String,
    pub project: String,
    pub policy: Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayPhase {
    #[default]
    Idle,
    Switching,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchIntent {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub started_at: i64,
}

/// 接力运行状态（持久化于 `app_settings[bridge_relay_state]`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RelayState {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub holder_account_id: Option<String>,
    #[serde(default)]
    pub phase: RelayPhase,
    #[serde(default)]
    pub switch: Option<SwitchIntent>,
    /// 当前隧道 origin 的 `sha256` 前 16 位（不落盘明文域名）。
    #[serde(default)]
    pub origin_tag: String,
    #[serde(default)]
    pub links: Vec<RelayLink>,
    #[serde(default)]
    pub last_held_at: BTreeMap<String, i64>,
    #[serde(default)]
    pub cooling_until: BTreeMap<String, i64>,
    /// 启用前策略快照；`None` 表示尚未采集（关闭接力时据此还原）。
    #[serde(default)]
    pub pre_relay_snapshot: Option<Vec<PolicySnapshotEntry>>,
    #[serde(default)]
    pub recent_auto_switches: Vec<i64>,
    #[serde(default)]
    pub auto_paused_reason: Option<String>,
    /// 换棒失败或中断后进入的安全态原因；存在时不自动选出持棒者，需用户确认。
    #[serde(default)]
    pub safe_mode_reason: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_event: Option<String>,
}

impl RelayState {
    /// 指定账号名下、当前隧道且仍存活的连接 ID（排序后返回，保证执行顺序稳定）。
    pub fn cids_of(&self, account_id: &str, live: &HashSet<String>) -> Vec<String> {
        let mut v: Vec<String> = self
            .links
            .iter()
            .filter(|l| {
                l.account_id == account_id
                    && live.contains(&l.cid)
                    && (self.origin_tag.is_empty() || l.origin_tag == self.origin_tag)
            })
            .map(|l| l.cid.clone())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn account_of(&self, cid: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|l| {
                l.cid == cid && (self.origin_tag.is_empty() || l.origin_tag == self.origin_tag)
            })
            .map(|l| l.account_id.as_str())
    }

    /// 隧道 origin 变化：旧连接全部失效，清空映射与持棒（不进入安全态，重新配对后可自动选出）。
    pub fn invalidate_for_origin_change(&mut self, new_tag: &str) {
        self.origin_tag = new_tag.to_string();
        self.links.clear();
        self.holder_account_id = None;
        self.phase = RelayPhase::Idle;
        self.switch = None;
        self.last_event =
            Some("隧道地址已变化：旧连接全部失效，请在各账号 Gemini 网页重新配对".into());
    }
}

// ---------------------------------------------------------------------------
// 策略模板
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyRole {
    Holder,
    Observer,
    /// 与上游「无策略记录」等价：全 deny + command=ask（关闭接力还原用）。
    ImplicitDefault,
}

/// 规范化观察者 read 模式，非法值一律按 `deny` 处理（Fail-Closed）。
pub fn normalize_mode(raw: &str) -> &'static str {
    match raw.trim() {
        "allow" => "allow",
        "ask" => "ask",
        _ => "deny",
    }
}

/// 按角色构造 `policy.save` 所需的完整策略对象（`commands=false` 时不带 `command` 键）。
pub fn build_policy(
    role: PolicyRole,
    cid: &str,
    tasks: &[String],
    commands: bool,
    observer_read: &str,
) -> Value {
    let (read, change, cmd, task_mode) = match role {
        PolicyRole::Holder => ("allow", "ask", "ask", Some("ask")),
        PolicyRole::Observer => (normalize_mode(observer_read), "deny", "deny", Some("deny")),
        PolicyRole::ImplicitDefault => ("deny", "deny", "ask", None),
    };
    let mut m = Map::new();
    m.insert("read".into(), json!(read));
    m.insert("write".into(), json!(change));
    m.insert("delete".into(), json!(change));
    m.insert("push".into(), json!(change));
    m.insert("power".into(), json!("deny"));
    let mut task_map = Map::new();
    if let Some(mode) = task_mode {
        for t in tasks {
            task_map.insert(t.clone(), json!(mode));
        }
    }
    m.insert("tasks".into(), Value::Object(task_map));
    m.insert("plugins".into(), json!({}));
    m.insert("connectionId".into(), json!(cid));
    if commands {
        m.insert("command".into(), json!(cmd));
        m.insert("commandAllowPrefixes".into(), json!([]));
    }
    Value::Object(m)
}

/// 判断现有策略是否已与期望策略一致（忽略 `connectionId`；期望不含 `command` 时不比较该键）。
pub fn policy_matches(current: &Value, desired: &Value) -> bool {
    let Some(want) = desired.as_object() else {
        return false;
    };
    want.iter()
        .filter(|(k, _)| k.as_str() != "connectionId")
        .all(|(k, v)| match k.as_str() {
            // 上游 `save` 会对缺失的 `commandAllowPrefixes` 补默认空数组，二者等价
            "commandAllowPrefixes" => current.get(k).cloned().unwrap_or_else(|| json!([])) == *v,
            "tasks" | "plugins" => current.get(k).cloned().unwrap_or_else(|| json!({})) == *v,
            _ => current.get(k) == Some(v),
        })
}

/// 持棒连接的策略是否需要修复：缺失、被降成观察者模板或被上游重置为全 deny 时需要；
/// 用户在扩展面板中对持棒连接做的其它个性化修改予以保留。
pub fn holder_needs_repair(current: Option<&Value>, observer_template: &Value) -> bool {
    let Some(cur) = current else {
        return true;
    };
    if policy_matches(cur, observer_template) {
        return true;
    }
    let all_deny = POLICY_KEYS
        .iter()
        .all(|k| cur.get(*k).and_then(Value::as_str) == Some("deny"));
    let cmd_closed = cur
        .get("command")
        .and_then(Value::as_str)
        .is_none_or(|c| c == "deny");
    all_deny && cmd_closed
}

// ---------------------------------------------------------------------------
// Native Host 抽象与控制面视图
// ---------------------------------------------------------------------------

/// Native Messaging `v1` 请求通道抽象（生产走本机 `native-host`，单测注入模拟实现）。
pub trait NativeHost: Sync {
    fn request(&self, req: Value) -> impl Future<Output = Result<Value>> + Send;
}

/// 生产实现：一次性拉起本机 `native-host` 进程。
pub struct RealNativeHost;

impl NativeHost for RealNativeHost {
    fn request(&self, req: Value) -> impl Future<Output = Result<Value>> + Send {
        crate::core::gemini_bridge::call_native_host_v1(req)
    }
}

/// `dashboard.get` 的结构化视图。
#[derive(Clone, Debug, Default)]
pub struct DashboardView {
    pub service_ready: bool,
    pub origin: Option<String>,
    pub commands: bool,
    /// `(连接 ID, 标签)`，保持上游返回顺序。
    pub connections: Vec<(String, String)>,
    /// `(项目 ID, 任务名列表)`。
    pub projects: Vec<(String, Vec<String>)>,
    pub policies: HashMap<(String, String), (i64, Value)>,
    pub active_calls: usize,
}

impl DashboardView {
    pub fn parse(data: &Value) -> Self {
        let service_ready = data.pointer("/service/state").and_then(Value::as_str) == Some("ready");
        let origin = data
            .pointer("/service/origin")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let commands = data
            .pointer("/capabilities/command")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let connections = data
            .get("connections")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| {
                        let id = c.get("id").and_then(Value::as_str)?;
                        let label = c.get("label").and_then(Value::as_str).unwrap_or("");
                        Some((id.to_string(), label.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let projects = data
            .get("projects")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        let id = p.get("id").and_then(Value::as_str)?;
                        let tasks = p
                            .get("tasks")
                            .and_then(Value::as_array)
                            .map(|t| {
                                t.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        Some((id.to_string(), tasks))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut policies = HashMap::new();
        if let Some(arr) = data.get("policies").and_then(Value::as_array) {
            for row in arr {
                let (Some(project), Some(policy)) = (
                    row.get("projectId").and_then(Value::as_str),
                    row.get("policy"),
                ) else {
                    continue;
                };
                let Some(cid) = policy.get("connectionId").and_then(Value::as_str) else {
                    continue;
                };
                let rev = row.get("revision").and_then(Value::as_i64).unwrap_or(0);
                policies.insert(
                    (cid.to_string(), project.to_string()),
                    (rev, policy.clone()),
                );
            }
        }
        let active_calls = data
            .get("activeCalls")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        Self {
            service_ready,
            origin,
            commands,
            connections,
            projects,
            policies,
            active_calls,
        }
    }

    pub fn cids(&self) -> HashSet<String> {
        self.connections.iter().map(|(id, _)| id.clone()).collect()
    }

    pub fn revision(&self, cid: &str, project: &str) -> i64 {
        self.policies
            .get(&(cid.to_string(), project.to_string()))
            .map(|(r, _)| *r)
            .unwrap_or(0)
    }

    pub fn policy(&self, cid: &str, project: &str) -> Option<&Value> {
        self.policies
            .get(&(cid.to_string(), project.to_string()))
            .map(|(_, p)| p)
    }
}

fn reply_error(reply: &Value) -> (String, String) {
    let code = reply
        .pointer("/error/code")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let msg = reply
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (code, msg)
}

/// 连接 ID 的展示尾号（与上游标签 `Gemini · <cid 末 8 位>` 一致，不含身份信息）。
pub fn cid_tail(cid: &str) -> &str {
    let n = cid.len();
    if n > 8 { &cid[n - 8..] } else { cid }
}

pub async fn fetch_view<H: NativeHost>(host: &H) -> Result<DashboardView> {
    let reply = host
        .request(json!({ "v": 1, "op": "dashboard.get" }))
        .await
        .context("调用 Native Host dashboard.get 失败")?;
    if reply.get("ok").and_then(Value::as_bool) != Some(true) {
        let (code, msg) = reply_error(&reply);
        bail!("dashboard.get 返回错误 {code}: {msg}");
    }
    let data = reply
        .get("data")
        .ok_or_else(|| anyhow!("dashboard.get 响应缺少 data"))?;
    Ok(DashboardView::parse(data))
}

/// 下发单条策略；遇到 `revision_conflict` 时重读控制面并重试（最多 `MAX_SAVE_RETRIES` 次）。
pub async fn save_policy<H: NativeHost>(
    host: &H,
    view: &mut DashboardView,
    cid: &str,
    project: &str,
    policy: &Value,
) -> Result<()> {
    for attempt in 0..=MAX_SAVE_RETRIES {
        let revision = view.revision(cid, project);
        let reply = host
            .request(json!({
                "v": 1,
                "op": "policy.save",
                "projectId": project,
                "policy": policy,
                "revision": revision,
            }))
            .await
            .with_context(|| {
                format!(
                    "调用 policy.save 失败（连接 …{} × {project}）",
                    cid_tail(cid)
                )
            })?;
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            let new_rev = reply
                .pointer("/data/revision")
                .and_then(Value::as_i64)
                .unwrap_or(revision + 1);
            let saved = reply
                .pointer("/data/policy")
                .cloned()
                .unwrap_or_else(|| policy.clone());
            view.policies
                .insert((cid.to_string(), project.to_string()), (new_rev, saved));
            return Ok(());
        }
        let (code, msg) = reply_error(&reply);
        if code == "revision_conflict" && attempt < MAX_SAVE_RETRIES {
            *view = fetch_view(host).await?;
            continue;
        }
        bail!(
            "policy.save 被拒绝（连接 …{} × {project}）：{code} {msg}",
            cid_tail(cid)
        );
    }
    bail!(
        "policy.save 连续 revision 冲突（连接 …{} × {project}）",
        cid_tail(cid)
    )
}

/// 将给定连接在全部项目上调整为目标角色（已一致则跳过）。返回实际写入次数。
async fn enforce_roles<H, F>(
    host: &H,
    view: &mut DashboardView,
    order: &[String],
    role_of: F,
    observer_read: &str,
    preserve_holder_custom: bool,
) -> Result<usize>
where
    H: NativeHost,
    F: Fn(&str) -> PolicyRole,
{
    let mut writes = 0usize;
    let live = view.cids();
    for cid in order.iter().filter(|c| live.contains(*c)) {
        let role = role_of(cid);
        let projects = view.projects.clone();
        for (project, tasks) in &projects {
            let desired = build_policy(role, cid, tasks, view.commands, observer_read);
            let current = view.policy(cid, project);
            let need = match role {
                PolicyRole::Holder if preserve_holder_custom => {
                    let observer = build_policy(
                        PolicyRole::Observer,
                        cid,
                        tasks,
                        view.commands,
                        observer_read,
                    );
                    holder_needs_repair(current, &observer)
                }
                _ => !current.is_some_and(|c| policy_matches(c, &desired)),
            };
            if need {
                save_policy(host, view, cid, project, &desired).await?;
                writes += 1;
            }
        }
    }
    Ok(writes)
}

/// 复核：除 `holders` 外全部连接 × 全部项目都必须是观察者模板。
fn verify_observers(
    view: &DashboardView,
    holders: &HashSet<String>,
    observer_read: &str,
) -> Result<()> {
    for (cid, _) in &view.connections {
        if holders.contains(cid) {
            continue;
        }
        for (project, tasks) in &view.projects {
            let want = build_policy(
                PolicyRole::Observer,
                cid,
                tasks,
                view.commands,
                observer_read,
            );
            if !view
                .policy(cid, project)
                .is_some_and(|c| policy_matches(c, &want))
            {
                bail!(
                    "复核失败：连接 …{} 在项目 {project} 上不是只读策略",
                    cid_tail(cid)
                );
            }
        }
    }
    Ok(())
}

fn verify_holders(
    view: &DashboardView,
    holders: &HashSet<String>,
    observer_read: &str,
) -> Result<()> {
    for cid in holders {
        for (project, tasks) in &view.projects {
            let observer = build_policy(
                PolicyRole::Observer,
                cid,
                tasks,
                view.commands,
                observer_read,
            );
            if holder_needs_repair(view.policy(cid, project), &observer) {
                bail!(
                    "复核失败：持棒连接 …{} 在项目 {project} 上未生效",
                    cid_tail(cid)
                );
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 换棒、启停与对账
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RelayConfig {
    pub observer_read: String,
    pub cooldown_secs: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchReason {
    /// 用户在 GUI / CLI 指定持棒账号。
    Manual,
    /// 「交给下一位」：交棒者进入冷却。
    Next,
    /// 自动触发（封禁、断连等），附原因。
    Auto(String),
}

#[derive(Clone, Debug, Default)]
pub struct SwitchOutcome {
    pub holder: Option<String>,
    pub writes: usize,
    pub active_calls: usize,
}

fn origin_tag_of(view: &DashboardView) -> Option<String> {
    view.origin.as_deref().map(origin_tag)
}

/// 失败后进入安全态：无人持棒，等待用户确认；对账循环会持续把所有连接降为只读。
fn enter_safe_mode<P>(state: &mut RelayState, persist: &mut P, reason: String) -> anyhow::Error
where
    P: FnMut(&RelayState) -> Result<()>,
{
    state.phase = RelayPhase::Idle;
    state.switch = None;
    state.holder_account_id = None;
    state.safe_mode_reason = Some(reason.clone());
    state.last_error = Some(reason.clone());
    let _ = persist(state);
    anyhow!(reason)
}

/// Fail-Closed 换棒：`to=None` 表示收回持棒（全员只读）。
pub async fn switch_holder<H, P>(
    host: &H,
    state: &mut RelayState,
    to: Option<String>,
    reason: SwitchReason,
    cfg: &RelayConfig,
    now: i64,
    mut persist: P,
) -> Result<SwitchOutcome>
where
    H: NativeHost,
    P: FnMut(&RelayState) -> Result<()>,
{
    // 0. 预检（失败则保持现状）
    let mut view = fetch_view(host)
        .await
        .context("预检失败：无法读取 Gemini Bridge 控制面")?;
    if !view.service_ready {
        bail!("Gemini Bridge 服务未在线，拒绝换棒");
    }
    if let Some(tag) = origin_tag_of(&view) {
        if !state.origin_tag.is_empty() && state.origin_tag != tag {
            state.invalidate_for_origin_change(&tag);
            let _ = persist(state);
            bail!("隧道地址已变化，原映射已作废，请重新配对后再选择持棒账号");
        }
        state.origin_tag = tag;
    }
    let live = view.cids();
    let target: HashSet<String> = match &to {
        Some(acc) => state.cids_of(acc, &live).into_iter().collect(),
        None => HashSet::new(),
    };
    if to.is_some() && target.is_empty() {
        bail!("目标账号没有存活且已归属的连接，无法持棒");
    }
    let from = state.holder_account_id.clone();
    let active_calls = view.active_calls;

    // 1. 落盘意图：先置为无人持棒（崩溃即安全）
    state.phase = RelayPhase::Switching;
    state.switch = Some(SwitchIntent {
        from: from.clone(),
        to: to.clone(),
        started_at: now,
    });
    state.holder_account_id = None;
    persist(state).context("落盘换棒意图失败，已中止")?;

    // 2/3. 降级旧持棒，再横扫其余全部连接（含未归属）
    let mut order: Vec<String> = from
        .as_deref()
        .map(|a| state.cids_of(a, &live))
        .unwrap_or_default();
    for (cid, _) in &view.connections {
        if !order.contains(cid) {
            order.push(cid.clone());
        }
    }
    order.retain(|c| !target.contains(c));
    let mut writes = match enforce_roles(
        host,
        &mut view,
        &order,
        |_| PolicyRole::Observer,
        &cfg.observer_read,
        false,
    )
    .await
    {
        Ok(n) => n,
        Err(e) => {
            return Err(enter_safe_mode(
                state,
                &mut persist,
                format!("降级旧持棒失败：{e:#}"),
            ));
        }
    };

    // 4. 复核（期间若出现新连接，同样先降为只读）
    let mut fresh = match fetch_view(host).await {
        Ok(v) => v,
        Err(e) => {
            return Err(enter_safe_mode(
                state,
                &mut persist,
                format!("复核读取失败：{e:#}"),
            ));
        }
    };
    let extra: Vec<String> = fresh
        .connections
        .iter()
        .map(|(c, _)| c.clone())
        .filter(|c| !target.contains(c))
        .collect();
    match enforce_roles(
        host,
        &mut fresh,
        &extra,
        |_| PolicyRole::Observer,
        &cfg.observer_read,
        false,
    )
    .await
    {
        Ok(n) => writes += n,
        Err(e) => {
            return Err(enter_safe_mode(
                state,
                &mut persist,
                format!("横扫只读失败：{e:#}"),
            ));
        }
    }
    if let Err(e) = verify_observers(&fresh, &target, &cfg.observer_read) {
        return Err(enter_safe_mode(state, &mut persist, format!("{e:#}")));
    }

    // 5. 升级新持棒
    if !target.is_empty() {
        let order: Vec<String> = {
            let mut v: Vec<String> = target.iter().cloned().collect();
            v.sort();
            v
        };
        match enforce_roles(
            host,
            &mut fresh,
            &order,
            |_| PolicyRole::Holder,
            &cfg.observer_read,
            false,
        )
        .await
        {
            Ok(n) => writes += n,
            Err(e) => {
                return Err(enter_safe_mode(
                    state,
                    &mut persist,
                    format!("升级新持棒失败：{e:#}"),
                ));
            }
        }
        // 6. 复核新持棒生效
        let check = match fetch_view(host).await {
            Ok(v) => v,
            Err(e) => {
                return Err(enter_safe_mode(
                    state,
                    &mut persist,
                    format!("持棒复核读取失败：{e:#}"),
                ));
            }
        };
        if let Err(e) = verify_holders(&check, &target, &cfg.observer_read)
            .and_then(|_| verify_observers(&check, &target, &cfg.observer_read))
        {
            return Err(enter_safe_mode(state, &mut persist, format!("{e:#}")));
        }
    }

    // 落盘最终态
    state.phase = RelayPhase::Idle;
    state.switch = None;
    state.holder_account_id = to.clone();
    state.safe_mode_reason = None;
    state.last_error = None;
    if let Some(ref acc) = to {
        state.last_held_at.insert(acc.clone(), now);
        state.cooling_until.remove(acc);
    }
    if reason == SwitchReason::Next
        && let Some(ref prev) = from
        && Some(prev) != to.as_ref()
    {
        state
            .cooling_until
            .insert(prev.clone(), now + cfg.cooldown_secs.max(0));
    }
    if let SwitchReason::Auto(_) = reason {
        state.recent_auto_switches.push(now);
        state
            .recent_auto_switches
            .retain(|t| now - *t <= AUTO_BURST_WINDOW_SECS);
    }
    state.last_event = Some(match (&reason, &to) {
        (SwitchReason::Auto(why), _) => format!("自动换棒：{why}"),
        (SwitchReason::Next, _) => "已交给下一位".into(),
        (SwitchReason::Manual, Some(_)) => "已手动指定持棒账号".into(),
        (SwitchReason::Manual, None) => "已收回持棒，全员只读".into(),
    });
    persist(state).context("落盘持棒结果失败")?;
    Ok(SwitchOutcome {
        holder: to,
        writes,
        active_calls,
    })
}

/// 启用接力：采集启用前策略快照（仅首次），随后由调用方执行换棒选出持棒者。
pub async fn capture_pre_relay_snapshot<H: NativeHost>(
    host: &H,
    state: &mut RelayState,
) -> Result<usize> {
    if state.pre_relay_snapshot.is_some() {
        return Ok(0);
    }
    let view = fetch_view(host).await?;
    if !view.service_ready {
        bail!("Gemini Bridge 服务未在线，无法启用接力");
    }
    let mut entries: Vec<PolicySnapshotEntry> = view
        .policies
        .iter()
        .map(|((cid, project), (_, policy))| PolicySnapshotEntry {
            cid: cid.clone(),
            project: project.clone(),
            policy: policy.clone(),
        })
        .collect();
    entries.sort_by(|a, b| (&a.cid, &a.project).cmp(&(&b.cid, &b.project)));
    let n = entries.len();
    state.pre_relay_snapshot = Some(entries);
    if let Some(tag) = origin_tag_of(&view) {
        if !state.origin_tag.is_empty() && state.origin_tag != tag {
            state.invalidate_for_origin_change(&tag);
        }
        state.origin_tag = tag;
    }
    Ok(n)
}

/// 关闭接力：按启用前快照还原；快照中没有的 `连接 × 项目` 写回与上游隐式默认等价的策略。
pub async fn restore_pre_relay<H: NativeHost>(host: &H, state: &mut RelayState) -> Result<usize> {
    let mut view = fetch_view(host).await?;
    if !view.service_ready {
        bail!("Gemini Bridge 服务未在线，暂时无法还原策略（关闭失败，接力仍保持开启）");
    }
    let snapshot: HashMap<(String, String), Value> = state
        .pre_relay_snapshot
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|e| ((e.cid, e.project), e.policy))
        .collect();
    let mut writes = 0usize;
    let connections = view.connections.clone();
    let projects = view.projects.clone();
    for (cid, _) in &connections {
        for (project, tasks) in &projects {
            let desired = match snapshot.get(&(cid.clone(), project.clone())) {
                Some(p) => p.clone(),
                None => build_policy(
                    PolicyRole::ImplicitDefault,
                    cid,
                    tasks,
                    view.commands,
                    "deny",
                ),
            };
            if view
                .policy(cid, project)
                .is_some_and(|c| policy_matches(c, &desired))
            {
                continue;
            }
            save_policy(host, &mut view, cid, project, &desired).await?;
            writes += 1;
        }
    }
    state.pre_relay_snapshot = None;
    state.holder_account_id = None;
    state.phase = RelayPhase::Idle;
    state.switch = None;
    state.safe_mode_reason = None;
    state.last_event = Some("已关闭接力并还原启用前策略".into());
    Ok(writes)
}

#[derive(Clone, Debug, Default)]
pub struct ReconcileReport {
    pub offline: bool,
    pub skipped_switching: bool,
    pub origin_changed: bool,
    pub writes: usize,
    pub live_cids: HashSet<String>,
    pub unmapped_cids: Vec<String>,
    pub labels: HashMap<String, String>,
    pub active_calls: usize,
    pub host_origin: Option<String>,
}

/// 对账：纠正被改动的只读策略、修复被重置的持棒策略、为新连接/新项目补齐策略。
pub async fn reconcile<H, P>(
    host: &H,
    state: &mut RelayState,
    cfg: &RelayConfig,
    now: i64,
    mut persist: P,
) -> Result<ReconcileReport>
where
    H: NativeHost,
    P: FnMut(&RelayState) -> Result<()>,
{
    let mut report = ReconcileReport::default();
    let mut view = fetch_view(host).await?;
    if !view.service_ready {
        report.offline = true;
        return Ok(report);
    }
    report.host_origin = view.origin.clone();
    if state.phase == RelayPhase::Switching {
        let started = state.switch.as_ref().map(|s| s.started_at).unwrap_or(0);
        if now - started < SWITCH_STALE_SECS {
            report.skipped_switching = true;
            return Ok(report);
        }
        state.phase = RelayPhase::Idle;
        state.switch = None;
        state.holder_account_id = None;
        state.safe_mode_reason = Some("检测到上次换棒中断，已进入无人持棒安全态".into());
        persist(state)?;
    }
    if let Some(tag) = origin_tag_of(&view) {
        if !state.origin_tag.is_empty() && state.origin_tag != tag {
            state.invalidate_for_origin_change(&tag);
            report.origin_changed = true;
            persist(state)?;
        } else if state.origin_tag.is_empty() {
            state.origin_tag = tag;
            persist(state)?;
        }
    }
    let live = view.cids();
    let holders: HashSet<String> = state
        .holder_account_id
        .as_deref()
        .map(|a| state.cids_of(a, &live).into_iter().collect())
        .unwrap_or_default();
    let order: Vec<String> = view.connections.iter().map(|(c, _)| c.clone()).collect();
    report.writes = enforce_roles(
        host,
        &mut view,
        &order,
        |cid| {
            if holders.contains(cid) {
                PolicyRole::Holder
            } else {
                PolicyRole::Observer
            }
        },
        &cfg.observer_read,
        true,
    )
    .await?;
    report.unmapped_cids = order
        .iter()
        .filter(|c| state.account_of(c).is_none())
        .cloned()
        .collect();
    report.labels = view.connections.iter().cloned().collect();
    report.live_cids = live;
    report.active_calls = view.active_calls;
    Ok(report)
}

// ---------------------------------------------------------------------------
// 候选排序与自动换棒判定
// ---------------------------------------------------------------------------

/// 持棒档位排序：ULTRA 先于 PRO；其余档位不参与接力。
pub fn tier_rank(tier: &str) -> Option<u8> {
    match tier.trim().to_ascii_uppercase().as_str() {
        "ULTRA" => Some(0),
        "PRO" => Some(1),
        _ => None,
    }
}

/// 账号级可持棒判定：禁用、封禁、需验证排除；`ide_ineligible` 仅影响 IDE，不排除。
pub fn account_relay_issue(acc: &AccountRecord) -> Option<&'static str> {
    if acc.disabled {
        return Some("账号已禁用");
    }
    if let Some(q) = acc.quota.as_ref() {
        if q.is_banned() {
            return Some("账号被封禁");
        }
        if q.validation_required {
            return Some("账号需要验证");
        }
    }
    None
}

/// 候选排序：未冷却优先 → 档位 → 最久未持棒（LRU）→ 序号；全部冷却时按最早结束冷却者优先。
pub fn rank_candidates(
    accounts: &[AccountRecord],
    state: &RelayState,
    live: &HashSet<String>,
    exclude: Option<&str>,
    now: i64,
) -> Vec<String> {
    let mut rows: Vec<(bool, i64, u8, i64, usize, String)> = accounts
        .iter()
        .enumerate()
        .filter(|(_, a)| Some(a.id.as_str()) != exclude)
        .filter(|(_, a)| account_relay_issue(a).is_none())
        .filter(|(_, a)| !state.cids_of(&a.id, live).is_empty())
        .filter_map(|(idx, a)| {
            let tier = tier_rank(a.tier_label())?;
            let cool = state.cooling_until.get(&a.id).copied().unwrap_or(0);
            let cooling = cool > now;
            let lru = state.last_held_at.get(&a.id).copied().unwrap_or(0);
            Some((
                cooling,
                if cooling { cool } else { 0 },
                tier,
                lru,
                idx,
                a.id.clone(),
            ))
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|r| r.5).collect()
}

/// 持棒账号是否触发自动换棒；返回触发原因。
pub fn holder_trigger(
    state: &RelayState,
    accounts: &[AccountRecord],
    live: &HashSet<String>,
) -> Option<String> {
    let holder = state.holder_account_id.as_deref()?;
    let Some(acc) = accounts.iter().find(|a| a.id == holder) else {
        return Some("持棒账号已被删除".into());
    };
    if let Some(issue) = account_relay_issue(acc) {
        return Some(format!("持棒{issue}"));
    }
    if state.cids_of(holder, live).is_empty() {
        return Some("持棒账号的连接已失效".into());
    }
    None
}

/// 自动换棒防抖熔断：返回 `Err(原因)` 表示本次不允许自动换棒。
pub fn auto_guard(state: &RelayState, now: i64) -> std::result::Result<(), String> {
    if let Some(ref why) = state.auto_paused_reason {
        return Err(why.clone());
    }
    let recent: Vec<i64> = state
        .recent_auto_switches
        .iter()
        .copied()
        .filter(|t| now - *t <= AUTO_BURST_WINDOW_SECS)
        .collect();
    if recent.len() >= AUTO_BURST_MAX {
        return Err(format!(
            "{} 分钟内已自动换棒 {} 次，已暂停自动换棒，请人工确认",
            AUTO_BURST_WINDOW_SECS / 60,
            recent.len()
        ));
    }
    if recent.iter().any(|t| now - *t < AUTO_MIN_INTERVAL_SECS) {
        return Err("距上次自动换棒不足 60 秒".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 连接 ↔ 账号映射
// ---------------------------------------------------------------------------

/// 上游连接 ID 派生算法（`owner_auth.py:236-238`）。
pub fn derive_cid(origin: &str, refresh_key: &str) -> String {
    let digest = sha256_hex(format!("{origin}/{refresh_key}").as_bytes());
    format!("link-{}", &digest[..32])
}

pub fn origin_tag(origin: &str) -> String {
    sha256_hex(origin.as_bytes())[..16].to_string()
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 只读读取 `owner.sqlite3` 中当前隧道的有效授权记录，返回 `(连接 ID, client_id)`。
pub fn read_owner_links(state_dir: &Path, origin: &str) -> Result<Vec<(String, String)>> {
    let db_path = state_dir.join("owner.sqlite3");
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let flags =
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(&db_path, flags)
        .context("只读打开 owner.sqlite3 失败")?;
    let _ = conn.busy_timeout(Duration::from_millis(400));
    let resource = format!("{origin}/mcp");
    let mut stmt =
        conn.prepare("SELECT k, client, data FROM records WHERE kind = 'refresh' AND expiry > ?1")?;
    let rows = stmt.query_map([now_secs()], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        ))
    })?;
    let mut out = Vec::new();
    for (k, client, data) in rows.flatten() {
        let res = serde_json::from_str::<Value>(&data).ok().and_then(|v| {
            v.get("resource")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        if res.as_deref() == Some(resource.as_str()) && !client.is_empty() {
            out.push((derive_cid(origin, &k), client));
        }
    }
    Ok(out)
}

/// 只读查询隔离 Profile 浏览记录中访问过的 `https://<host>/authorize?…client_id=…`。
/// 先把 `places.sqlite`（含 `-wal`）复制到临时目录再查询，避免与运行中的浏览器争锁；
/// 只匹配隧道授权地址，结果不写日志，临时副本用完即删。
pub fn read_profile_authorize_clients(profile_dir: &Path, host: &str) -> Result<HashSet<String>> {
    let src = profile_dir.join("places.sqlite");
    if !src.is_file() || host.is_empty() {
        return Ok(HashSet::new());
    }
    let tmp = std::env::temp_dir().join(format!("agy-route-relay-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp)?;
    let result = (|| -> Result<HashSet<String>> {
        let dst = tmp.join("places.sqlite");
        std::fs::copy(&src, &dst).context("复制 places.sqlite 失败")?;
        let wal = profile_dir.join("places.sqlite-wal");
        if wal.is_file() {
            let _ = std::fs::copy(&wal, tmp.join("places.sqlite-wal"));
        }
        let conn = rusqlite::Connection::open(&dst)?;
        let pattern = format!("https://{host}/authorize?%");
        let mut stmt = conn.prepare("SELECT url FROM moz_places WHERE url LIKE ?1")?;
        let rows = stmt.query_map([pattern], |row| row.get::<_, String>(0))?;
        let mut out = HashSet::new();
        for raw in rows.flatten() {
            if let Ok(u) = url::Url::parse(&raw)
                && u.host_str() == Some(host)
                && let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "client_id")
                && !v.is_empty()
            {
                out.insert(v.into_owned());
            }
        }
        Ok(out)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

/// 依据「Profile → client_id」与「client_id → 连接 ID」合成映射；同一 client 出现在多个账号即判为未归属。
pub fn resolve_links_from_history(
    owner_links: &[(String, String)],
    profile_clients: &HashMap<String, HashSet<String>>,
    live: &HashSet<String>,
    origin_tag: &str,
    now: i64,
) -> (Vec<RelayLink>, Vec<String>) {
    let mut by_client: HashMap<&str, Vec<&str>> = HashMap::new();
    for (acc, clients) in profile_clients {
        for c in clients {
            by_client.entry(c.as_str()).or_default().push(acc.as_str());
        }
    }
    let mut links = Vec::new();
    let mut unresolved = Vec::new();
    for (cid, client) in owner_links {
        if !live.contains(cid) {
            continue;
        }
        match by_client.get(client.as_str()).map(Vec::as_slice) {
            Some([only]) => links.push(RelayLink {
                cid: cid.clone(),
                account_id: (*only).to_string(),
                client_id: client.clone(),
                origin_tag: origin_tag.to_string(),
                source: LinkSource::ProfileHistory,
                bound_at: now,
            }),
            _ => unresolved.push(cid.clone()),
        }
    }
    (links, unresolved)
}

/// 合并映射：浏览记录结果覆盖推断结果，但不覆盖用户手动绑定；剔除当前隧道已不存在的连接。
pub fn merge_links(state: &mut RelayState, found: Vec<RelayLink>, live: &HashSet<String>) {
    let tag = state.origin_tag.clone();
    state
        .links
        .retain(|l| live.contains(&l.cid) && (tag.is_empty() || l.origin_tag == tag));
    for link in found {
        match state.links.iter_mut().find(|l| l.cid == link.cid) {
            Some(existing) if existing.source == LinkSource::Manual => {}
            Some(existing) => *existing = link,
            None => state.links.push(link),
        }
    }
}

/// 时间窗兜底：仅当恰好 1 条未归属连接、且时间窗内只打开过 1 个账号的 Gemini 网页时归属。
pub fn bind_by_time_window(
    state: &mut RelayState,
    unresolved: &[String],
    recent_opens: &[(String, i64)],
    now: i64,
) -> Option<String> {
    if unresolved.len() != 1 {
        return None;
    }
    let accounts: HashSet<&str> = recent_opens
        .iter()
        .filter(|(_, t)| now - *t <= TIME_WINDOW_SECS)
        .map(|(a, _)| a.as_str())
        .collect();
    if accounts.len() != 1 {
        return None;
    }
    let acc = accounts.into_iter().next()?.to_string();
    let cid = unresolved[0].clone();
    if state.links.iter().any(|l| l.cid == cid) {
        return None;
    }
    state.links.push(RelayLink {
        cid,
        account_id: acc.clone(),
        client_id: String::new(),
        origin_tag: state.origin_tag.clone(),
        source: LinkSource::TimeWindow,
        bound_at: now,
    });
    Some(acc)
}

/// 手动绑定：按连接标签末 8 位匹配存活连接。
pub fn bind_manual(
    state: &mut RelayState,
    live: &HashSet<String>,
    tail: &str,
    account_id: &str,
    now: i64,
) -> Result<String> {
    let tail = tail.trim().trim_start_matches("Gemini · ").trim();
    if tail.len() < 4 {
        bail!("连接标签尾号至少 4 位");
    }
    let hits: Vec<&String> = live.iter().filter(|c| c.ends_with(tail)).collect();
    let cid = match hits.as_slice() {
        [one] => (*one).clone(),
        [] => bail!("没有找到尾号为 {tail} 的存活连接"),
        _ => bail!("尾号 {tail} 匹配到多条连接，请输入更长的尾号"),
    };
    state.links.retain(|l| l.cid != cid);
    state.links.push(RelayLink {
        cid: cid.clone(),
        account_id: account_id.to_string(),
        client_id: String::new(),
        origin_tag: state.origin_tag.clone(),
        source: LinkSource::Manual,
        bound_at: now,
    });
    Ok(cid)
}

// ---------------------------------------------------------------------------
// 展示摘要（供 GUI / CLI；只含账号 ID 与连接尾号，展示层再做隐私遮蔽）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RelayRow {
    pub account_id: String,
    pub cid_tail: String,
    pub source: LinkSource,
    pub is_holder: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RelaySummary {
    pub enabled: bool,
    pub auto_switch: bool,
    pub service_ready: bool,
    pub holder_account_id: Option<String>,
    pub switching: bool,
    pub rows: Vec<RelayRow>,
    pub unmapped_tails: Vec<String>,
    pub next_candidate: Option<String>,
    pub cooling_until: BTreeMap<String, i64>,
    pub last_error: Option<String>,
    pub safe_mode_reason: Option<String>,
    pub auto_paused_reason: Option<String>,
    pub last_event: Option<String>,
    pub last_reconcile_at: i64,
}

#[allow(clippy::too_many_arguments)]
pub fn build_summary(
    state: &RelayState,
    enabled: bool,
    auto_switch: bool,
    accounts: &[AccountRecord],
    live: &HashSet<String>,
    unmapped: &[String],
    service_ready: bool,
    last_reconcile_at: i64,
    now: i64,
) -> RelaySummary {
    let order: HashMap<&str, usize> = accounts
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id.as_str(), i))
        .collect();
    let mut rows: Vec<RelayRow> = state
        .links
        .iter()
        .filter(|l| {
            live.contains(&l.cid)
                && (state.origin_tag.is_empty() || l.origin_tag == state.origin_tag)
        })
        .map(|l| RelayRow {
            account_id: l.account_id.clone(),
            cid_tail: cid_tail(&l.cid).to_string(),
            source: l.source,
            is_holder: state.holder_account_id.as_deref() == Some(l.account_id.as_str()),
        })
        .collect();
    rows.sort_by_key(|r| {
        (
            order
                .get(r.account_id.as_str())
                .copied()
                .unwrap_or(usize::MAX),
            r.cid_tail.clone(),
        )
    });
    RelaySummary {
        enabled,
        auto_switch,
        service_ready,
        holder_account_id: state.holder_account_id.clone(),
        switching: state.phase == RelayPhase::Switching,
        rows,
        unmapped_tails: unmapped.iter().map(|c| cid_tail(c).to_string()).collect(),
        next_candidate: rank_candidates(
            accounts,
            state,
            live,
            state.holder_account_id.as_deref(),
            now,
        )
        .into_iter()
        .next(),
        cooling_until: state
            .cooling_until
            .iter()
            .filter(|(_, t)| **t > now)
            .map(|(k, v)| (k.clone(), *v))
            .collect(),
        last_error: state.last_error.clone(),
        safe_mode_reason: state.safe_mode_reason.clone(),
        auto_paused_reason: state.auto_paused_reason.clone(),
        last_event: state.last_event.clone(),
        last_reconcile_at,
    }
}

// ---------------------------------------------------------------------------
// 纯 Rust SHA-256（仅用于与上游一致地派生连接 ID，避免新增依赖）
// ---------------------------------------------------------------------------

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate().take(16) {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{AppSettings, DeviceProfile, OAuthToken, QuotaSnapshot};
    use std::sync::Mutex as StdMutex;

    // ---------- 模拟 Native Host（实现 dashboard.get / policy.save 的上游语义） ----------

    #[derive(Default)]
    struct MockInner {
        connections: Vec<String>,
        projects: Vec<(String, Vec<String>)>,
        policies: HashMap<(String, String), (i64, Value)>,
        commands: bool,
        ready: bool,
        origin: String,
        calls: Vec<String>,
        conflicts_left: usize,
        fail_save_for: Option<String>,
        active_calls: usize,
    }

    struct MockHost(StdMutex<MockInner>);

    impl MockHost {
        fn new(cids: &[&str], projects: &[(&str, &[&str])]) -> Self {
            Self(StdMutex::new(MockInner {
                connections: cids.iter().map(|s| s.to_string()).collect(),
                projects: projects
                    .iter()
                    .map(|(p, t)| (p.to_string(), t.iter().map(|s| s.to_string()).collect()))
                    .collect(),
                commands: true,
                ready: true,
                origin: "https://fixture-example.trycloudflare.com".into(),
                ..Default::default()
            }))
        }
        fn calls(&self) -> Vec<String> {
            self.0.lock().unwrap().calls.clone()
        }
        fn policy(&self, cid: &str, project: &str) -> Option<Value> {
            self.0
                .lock()
                .unwrap()
                .policies
                .get(&(cid.to_string(), project.to_string()))
                .map(|(_, p)| p.clone())
        }
        fn set_policy(&self, cid: &str, project: &str, policy: Value) {
            let mut g = self.0.lock().unwrap();
            let rev = g
                .policies
                .get(&(cid.to_string(), project.to_string()))
                .map(|(r, _)| *r)
                .unwrap_or(0);
            g.policies
                .insert((cid.to_string(), project.to_string()), (rev + 1, policy));
        }
    }

    impl NativeHost for MockHost {
        fn request(&self, req: Value) -> impl Future<Output = Result<Value>> + Send {
            let mut g = self.0.lock().unwrap();
            let op = req["op"].as_str().unwrap_or("").to_string();
            let reply = match op.as_str() {
                "dashboard.get" => {
                    g.calls.push("dashboard".into());
                    json!({
                        "v": 1, "ok": true,
                        "data": {
                            "service": if g.ready { json!({"state": "ready", "origin": g.origin}) } else { json!({"state": "offline"}) },
                            "capabilities": {"command": g.commands},
                            "connections": g.connections.iter().map(|c| json!({"id": c, "label": format!("Gemini · {}", cid_tail(c))})).collect::<Vec<_>>(),
                            "projects": g.projects.iter().map(|(p, t)| json!({"id": p, "tasks": t})).collect::<Vec<_>>(),
                            "policies": g.policies.iter().map(|((_, p), (r, pol))| json!({"projectId": p, "policy": pol, "revision": r})).collect::<Vec<_>>(),
                            "activeCalls": (0..g.active_calls).map(|i| json!({"id": i})).collect::<Vec<_>>(),
                        }
                    })
                }
                "policy.save" => {
                    let project = req["projectId"].as_str().unwrap().to_string();
                    let policy = req["policy"].clone();
                    let cid = policy["connectionId"].as_str().unwrap().to_string();
                    let role = if policy["write"] == "ask" {
                        "holder"
                    } else if policy["read"] == "deny" && policy["command"] == "ask" {
                        "default"
                    } else {
                        "observer"
                    };
                    g.calls
                        .push(format!("save:{}:{project}:{role}", cid_tail(&cid)));
                    let key = (cid.clone(), project.clone());
                    let saved_rev = g.policies.get(&key).map(|(r, _)| *r).unwrap_or(0);
                    if g.fail_save_for.as_deref() == Some(cid.as_str()) {
                        json!({"v": 1, "ok": false, "error": {"code": "unavailable", "message": "mock failure"}})
                    } else if g.conflicts_left > 0 {
                        g.conflicts_left -= 1;
                        g.policies.insert(
                            key,
                            (saved_rev + 1, json!({"connectionId": cid, "read": "deny"})),
                        );
                        json!({"v": 1, "ok": false, "error": {"code": "revision_conflict", "message": "conflict"}})
                    } else if req["revision"].as_i64() != Some(saved_rev) {
                        json!({"v": 1, "ok": false, "error": {"code": "revision_conflict", "message": "stale"}})
                    } else if !g.connections.contains(&cid) {
                        json!({"v": 1, "ok": false, "error": {"code": "unknown_connection", "message": ""}})
                    } else {
                        g.policies.insert(key, (saved_rev + 1, policy.clone()));
                        json!({"v": 1, "ok": true, "data": {"projectId": project, "policy": policy, "revision": saved_rev + 1}})
                    }
                }
                _ => json!({"v": 1, "ok": false, "error": {"code": "unsupported", "message": ""}}),
            };
            std::future::ready(Ok(reply))
        }
    }

    const A1: &str = "link-aaaaaaaaaaaaaaaaaaaaaaaa00000001";
    const A7: &str = "link-aaaaaaaaaaaaaaaaaaaaaaaa00000007";
    const P3: &str = "link-aaaaaaaaaaaaaaaaaaaaaaaa00000003";
    const P4: &str = "link-aaaaaaaaaaaaaaaaaaaaaaaa00000004";

    fn cfg() -> RelayConfig {
        RelayConfig {
            observer_read: "allow".into(),
            cooldown_secs: 300 * 60,
        }
    }

    fn account(id: &str, tier: &str) -> AccountRecord {
        AccountRecord {
            id: id.into(),
            email: format!("{id}@example.invalid"),
            name: None,
            token: OAuthToken::default(),
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: Some(QuotaSnapshot {
                subscription_tier: Some(tier.into()),
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            created_at: 0,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred: false,
        }
    }

    fn four_accounts() -> Vec<AccountRecord> {
        vec![
            account("acc1", "ULTRA"),
            account("acc2", "FREE"),
            account("acc3", "PRO"),
            account("acc4", "PRO"),
            account("acc5", "PRO"),
            account("acc6", "PRO"),
            account("acc7", "ULTRA"),
        ]
    }

    fn mapped_state() -> RelayState {
        let tag = origin_tag("https://fixture-example.trycloudflare.com");
        let mk = |cid: &str, acc: &str| RelayLink {
            cid: cid.into(),
            account_id: acc.into(),
            client_id: String::new(),
            origin_tag: tag.clone(),
            source: LinkSource::ProfileHistory,
            bound_at: 0,
        };
        RelayState {
            origin_tag: tag.clone(),
            links: vec![
                mk(A1, "acc1"),
                mk(A7, "acc7"),
                mk(P3, "acc3"),
                mk(P4, "acc4"),
            ],
            ..Default::default()
        }
    }

    fn live() -> HashSet<String> {
        [A1, A7, P3, P4].iter().map(|s| s.to_string()).collect()
    }

    fn mock4() -> MockHost {
        MockHost::new(
            &[A1, A7, P3, P4],
            &[("proj-a", &["build"]), ("proj-b", &[])],
        )
    }

    // ---------- U1 策略模板 ----------

    #[test]
    fn u1_policy_templates_follow_capabilities() {
        let tasks = vec!["build".to_string(), "test".to_string()];
        let holder = build_policy(PolicyRole::Holder, A1, &tasks, true, "allow");
        assert_eq!(holder["read"], "allow");
        assert_eq!(holder["write"], "ask");
        assert_eq!(holder["power"], "deny");
        assert_eq!(holder["command"], "ask");
        assert_eq!(holder["tasks"]["build"], "ask");
        assert_eq!(holder["connectionId"], A1);

        let obs = build_policy(PolicyRole::Observer, A1, &tasks, true, "allow");
        assert_eq!(
            obs["command"], "deny",
            "观察者必须显式 deny 命令（上游缺省为 ask）"
        );
        assert_eq!(obs["write"], "deny");
        assert_eq!(obs["tasks"]["test"], "deny");
        assert_eq!(obs["plugins"], json!({}));

        let no_cmd = build_policy(PolicyRole::Observer, A1, &tasks, false, "allow");
        assert!(no_cmd.get("command").is_none() && no_cmd.get("commandAllowPrefixes").is_none());

        let odd = build_policy(PolicyRole::Observer, A1, &tasks, true, "whatever");
        assert_eq!(odd["read"], "deny", "非法 observer_read 一律 Fail-Closed");

        let def = build_policy(PolicyRole::ImplicitDefault, A1, &tasks, true, "allow");
        assert_eq!(def["read"], "deny");
        assert_eq!(def["command"], "ask");
        assert_eq!(def["tasks"], json!({}));

        assert!(policy_matches(&obs, &obs));
        assert!(!policy_matches(&holder, &obs));
        assert!(holder_needs_repair(None, &obs));
        assert!(holder_needs_repair(Some(&obs), &obs));
        let reset = json!({"read":"deny","write":"deny","delete":"deny","push":"deny","power":"deny","tasks":{},"plugins":{},"connectionId":A1});
        assert!(
            holder_needs_repair(Some(&reset), &obs),
            "上游 catalog 重置后需修复"
        );
        let mut custom = holder.clone();
        custom["write"] = json!("allow");
        assert!(
            !holder_needs_repair(Some(&custom), &obs),
            "保留用户对持棒连接的个性化修改"
        );
    }

    // ---------- U2 候选排序 ----------

    #[test]
    fn u2_candidates_ultra_first_then_pro_with_cooling() {
        let accounts = four_accounts();
        let mut st = mapped_state();
        let l = live();
        assert_eq!(
            rank_candidates(&accounts, &st, &l, None, 1000),
            vec!["acc1", "acc7", "acc3", "acc4"]
        );

        // 模拟连续「交给下一位」：#1 → #7 → #3 → #4 → 冷却最早结束者
        st.holder_account_id = Some("acc1".into());
        let mut now = 1000;
        let mut seq = vec!["acc1".to_string()];
        for _ in 0..4 {
            let cur = st.holder_account_id.clone().unwrap();
            let next = rank_candidates(&accounts, &st, &l, Some(&cur), now)
                .into_iter()
                .next()
                .unwrap();
            st.cooling_until.insert(cur, now + 18_000);
            st.last_held_at.insert(next.clone(), now);
            st.holder_account_id = Some(next.clone());
            seq.push(next);
            now += 60;
        }
        assert_eq!(seq, vec!["acc1", "acc7", "acc3", "acc4", "acc1"]);

        // 排除规则：封禁 / 需验证 / 禁用 / 无连接；ide_ineligible 不排除
        let mut accts = four_accounts();
        accts[0].quota.as_mut().unwrap().validation_required = true;
        accts[6].disabled = true;
        accts[2].quota.as_mut().unwrap().ide_ineligible = true;
        let st2 = mapped_state();
        assert_eq!(
            rank_candidates(&accts, &st2, &l, None, 0),
            vec!["acc3", "acc4"]
        );
    }

    // ---------- U3 cid 派生与 owner.sqlite3 读取 ----------

    #[test]
    fn u3_sha256_and_cid_derivation_match_upstream() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(&[b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
        let origin = "https://fixture-example.trycloudflare.com";
        let k = sha256_hex(b"fixture-refresh-token");
        assert_eq!(
            k,
            "2f9328627be5e0c0beb0a09fbffd7849cb34b2c6aae7b302c2b093f931ea7f5d"
        );
        assert_eq!(
            derive_cid(origin, &k),
            "link-34601d13087a9306b8507b7bbf64dbfe"
        );
        assert_eq!(origin_tag(origin), "f437259ffef5ae2e");

        let dir = std::env::temp_dir().join(format!("agy-relay-u3-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        {
            let conn = rusqlite::Connection::open(dir.join("owner.sqlite3")).unwrap();
            conn.execute_batch("CREATE TABLE records(kind TEXT, k TEXT, client TEXT, expiry INTEGER, data TEXT, PRIMARY KEY(kind,k));").unwrap();
            let far = now_secs() + 3600;
            let ok_data = json!({"resource": format!("{origin}/mcp")}).to_string();
            let other = json!({"resource": "https://old.trycloudflare.com/mcp"}).to_string();
            conn.execute(
                "INSERT INTO records VALUES ('refresh', ?1, 'client-x', ?2, ?3)",
                rusqlite::params![k, far, ok_data],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO records VALUES ('refresh', 'k-old', 'client-y', ?1, ?2)",
                rusqlite::params![far, other],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO records VALUES ('refresh', 'k-exp', 'client-z', 1, ?1)",
                rusqlite::params![ok_data],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO records VALUES ('client', 'client-x', 'client-x', ?1, '{}')",
                rusqlite::params![far],
            )
            .unwrap();
        }
        let links = read_owner_links(&dir, origin).unwrap();
        assert_eq!(
            links,
            vec![(
                "link-34601d13087a9306b8507b7bbf64dbfe".to_string(),
                "client-x".to_string()
            )]
        );

        // Profile 浏览记录
        {
            let conn = rusqlite::Connection::open(dir.join("places.sqlite")).unwrap();
            conn.execute_batch("CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT);")
                .unwrap();
            for u in [
                "https://fixture-example.trycloudflare.com/authorize?response_type=code&client_id=client-x&state=s",
                "https://evil.example/authorize?client_id=client-evil",
                "https://fixture-example.trycloudflare.com/owner/abc",
            ] {
                conn.execute("INSERT INTO moz_places(url) VALUES (?1)", [u])
                    .unwrap();
            }
        }
        let clients =
            read_profile_authorize_clients(&dir, "fixture-example.trycloudflare.com").unwrap();
        assert_eq!(clients, HashSet::from(["client-x".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- U4 映射冲突 ----------

    #[test]
    fn u4_conflicting_client_is_unresolved() {
        let owner = vec![
            (A1.to_string(), "c1".to_string()),
            (A7.to_string(), "c7".to_string()),
        ];
        let mut pc = HashMap::new();
        pc.insert(
            "acc1".to_string(),
            HashSet::from(["c1".to_string(), "c7".to_string()]),
        );
        pc.insert("acc7".to_string(), HashSet::from(["c7".to_string()]));
        let (links, unresolved) = resolve_links_from_history(&owner, &pc, &live(), "tag", 5);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].account_id, "acc1");
        assert_eq!(unresolved, vec![A7.to_string()]);

        let mut st = RelayState {
            origin_tag: "tag".into(),
            ..Default::default()
        };
        st.links.push(RelayLink {
            cid: A1.into(),
            account_id: "acc9".into(),
            client_id: String::new(),
            origin_tag: "tag".into(),
            source: LinkSource::Manual,
            bound_at: 1,
        });
        merge_links(&mut st, links, &live());
        assert_eq!(st.account_of(A1), Some("acc9"), "手动绑定不被覆盖");

        // 时间窗兜底：只有 1 条未归属且窗口内只开过 1 个账号
        assert_eq!(
            bind_by_time_window(&mut st, &unresolved, &[("acc7".into(), 100)], 200),
            Some("acc7".into())
        );
        assert_eq!(
            bind_by_time_window(
                &mut st,
                &[P3.into()],
                &[("acc3".into(), 100), ("acc4".into(), 150)],
                200
            ),
            None
        );
        // 手动按尾号绑定
        let cid = bind_manual(&mut st, &live(), "00000004", "acc4", 300).unwrap();
        assert_eq!(cid, P4);
        assert!(
            bind_manual(&mut st, &live(), "0000", "acc4", 300).is_err(),
            "多条命中需更长尾号"
        );
    }

    // ---------- U5 换棒顺序 Fail-Closed ----------

    #[tokio::test]
    async fn u5_switch_demotes_before_promoting() {
        let host = mock4();
        let mut st = mapped_state();
        let mut persisted: Vec<RelayState> = Vec::new();
        let out = switch_holder(
            &host,
            &mut st,
            Some("acc1".into()),
            SwitchReason::Manual,
            &cfg(),
            100,
            |s| {
                persisted.push(s.clone());
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(out.holder.as_deref(), Some("acc1"));
        assert_eq!(persisted[0].phase, RelayPhase::Switching);
        assert_eq!(
            persisted[0].holder_account_id, None,
            "意图落盘时先置为无人持棒"
        );
        assert_eq!(st.holder_account_id.as_deref(), Some("acc1"));
        assert_eq!(host.policy(A7, "proj-a").unwrap()["command"], "deny");
        assert_eq!(host.policy(A1, "proj-b").unwrap()["write"], "ask");

        // 换棒 #1 → #7（交给下一位）：所有 observer 写入必须早于 holder 写入
        let before = host.calls().len();
        switch_holder(
            &host,
            &mut st,
            Some("acc7".into()),
            SwitchReason::Next,
            &cfg(),
            200,
            |_| Ok(()),
        )
        .await
        .unwrap();
        let calls: Vec<String> = host.calls()[before..]
            .iter()
            .filter(|c| c.starts_with("save:"))
            .cloned()
            .collect();
        let first_holder = calls.iter().position(|c| c.ends_with(":holder")).unwrap();
        assert!(
            calls[..first_holder]
                .iter()
                .any(|c| c.starts_with("save:00000001") && c.ends_with(":observer")),
            "先降旧持棒"
        );
        assert!(
            calls[first_holder..].iter().all(|c| c.ends_with(":holder")),
            "升级之后不再有降级写入"
        );
        assert_eq!(host.policy(A1, "proj-a").unwrap()["write"], "deny");
        assert_eq!(host.policy(A7, "proj-a").unwrap()["write"], "ask");
        assert!(
            st.cooling_until.get("acc1").copied().unwrap_or(0) > 200,
            "交棒者进入冷却"
        );
    }

    #[tokio::test]
    async fn u5_failure_never_promotes() {
        let host = mock4();
        let mut st = mapped_state();
        switch_holder(
            &host,
            &mut st,
            Some("acc1".into()),
            SwitchReason::Manual,
            &cfg(),
            100,
            |_| Ok(()),
        )
        .await
        .unwrap();
        host.0.lock().unwrap().fail_save_for = Some(A1.into());
        let err = switch_holder(
            &host,
            &mut st,
            Some("acc7".into()),
            SwitchReason::Manual,
            &cfg(),
            200,
            |_| Ok(()),
        )
        .await;
        assert!(err.is_err());
        assert_eq!(st.holder_account_id, None, "失败停在无人持棒");
        assert!(st.safe_mode_reason.is_some());
        assert!(
            !host
                .calls()
                .iter()
                .any(|c| c.starts_with("save:00000007") && c.ends_with(":holder")),
            "降级失败绝不升级新持棒"
        );
    }

    // ---------- U6 revision 冲突重试 ----------

    #[tokio::test]
    async fn u6_revision_conflict_retries_then_safe_mode() {
        let host = mock4();
        host.0.lock().unwrap().conflicts_left = 2;
        let mut st = mapped_state();
        switch_holder(
            &host,
            &mut st,
            Some("acc3".into()),
            SwitchReason::Manual,
            &cfg(),
            10,
            |_| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(st.holder_account_id.as_deref(), Some("acc3"));

        let host2 = mock4();
        host2.0.lock().unwrap().conflicts_left = 100;
        let mut st2 = mapped_state();
        assert!(
            switch_holder(
                &host2,
                &mut st2,
                Some("acc3".into()),
                SwitchReason::Manual,
                &cfg(),
                10,
                |_| Ok(())
            )
            .await
            .is_err()
        );
        assert_eq!(st2.holder_account_id, None);
    }

    // ---------- U7 崩溃恢复与对账 ----------

    #[tokio::test]
    async fn u7_stale_switching_recovers_to_safe_state_and_reconcile_repairs() {
        let host = mock4();
        let mut st = mapped_state();
        st.phase = RelayPhase::Switching;
        st.holder_account_id = Some("acc1".into());
        st.switch = Some(SwitchIntent {
            from: None,
            to: Some("acc1".into()),
            started_at: 0,
        });
        let rep = reconcile(&host, &mut st, &cfg(), 10, |_| Ok(()))
            .await
            .unwrap();
        assert!(rep.skipped_switching, "进行中的换棒不被打断");
        let rep = reconcile(&host, &mut st, &cfg(), 10_000, |_| Ok(()))
            .await
            .unwrap();
        assert!(!rep.skipped_switching);
        assert_eq!(st.holder_account_id, None);
        assert!(st.safe_mode_reason.is_some());
        assert_eq!(
            host.policy(A1, "proj-a").unwrap()["write"],
            "deny",
            "中断后全员只读"
        );

        // 持棒策略被上游重置 → 对账修复；观察者被手改 → 对账纠正
        st.safe_mode_reason = None;
        switch_holder(
            &host,
            &mut st,
            Some("acc7".into()),
            SwitchReason::Manual,
            &cfg(),
            20_000,
            |_| Ok(()),
        )
        .await
        .unwrap();
        host.set_policy(A7, "proj-a", json!({"read":"deny","write":"deny","delete":"deny","push":"deny","power":"deny","tasks":{},"plugins":{},"connectionId":A7}));
        host.set_policy(
            P3,
            "proj-b",
            build_policy(PolicyRole::Holder, P3, &[], true, "allow"),
        );
        let rep = reconcile(&host, &mut st, &cfg(), 20_010, |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(rep.writes, 2);
        assert_eq!(host.policy(A7, "proj-a").unwrap()["write"], "ask");
        assert_eq!(host.policy(P3, "proj-b").unwrap()["write"], "deny");

        // 新连接出现 → 立即只读并报告为未归属
        host.0
            .lock()
            .unwrap()
            .connections
            .push("link-new0000000000000000000000000099".into());
        let rep = reconcile(&host, &mut st, &cfg(), 20_020, |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(
            rep.unmapped_cids,
            vec!["link-new0000000000000000000000000099".to_string()]
        );
        assert_eq!(
            host.policy("link-new0000000000000000000000000099", "proj-a")
                .unwrap()["command"],
            "deny"
        );

        // origin 变化 → 映射作废、持棒清空
        host.0.lock().unwrap().origin = "https://another.trycloudflare.com".into();
        let rep = reconcile(&host, &mut st, &cfg(), 20_030, |_| Ok(()))
            .await
            .unwrap();
        assert!(rep.origin_changed);
        assert!(st.links.is_empty() && st.holder_account_id.is_none());
    }

    // ---------- U8 自动换棒判定与熔断 ----------

    #[test]
    fn u8_auto_trigger_and_guard() {
        let mut accounts = four_accounts();
        let mut st = mapped_state();
        st.holder_account_id = Some("acc1".into());
        assert_eq!(holder_trigger(&st, &accounts, &live()), None);
        accounts[0].quota.as_mut().unwrap().ban_probe_status = Some("banned".into());
        assert_eq!(
            holder_trigger(&st, &accounts, &live()).as_deref(),
            Some("持棒账号被封禁")
        );
        let accounts = four_accounts();
        let mut l = live();
        l.remove(A1);
        assert_eq!(
            holder_trigger(&st, &accounts, &l).as_deref(),
            Some("持棒账号的连接已失效")
        );

        assert!(auto_guard(&st, 1000).is_ok());
        st.recent_auto_switches = vec![990];
        assert!(auto_guard(&st, 1000).is_err(), "60 秒内不重复自动换棒");
        st.recent_auto_switches = vec![500, 700, 900];
        assert!(auto_guard(&st, 1000).unwrap_err().contains("暂停"));
    }

    // ---------- U9 旧配置升级 ----------

    #[test]
    fn u9_legacy_settings_default_relay_off() {
        let mut v = serde_json::to_value(AppSettings::default()).unwrap();
        let obj = v.as_object_mut().unwrap();
        obj.retain(|k, _| !k.starts_with("gemini_bridge_relay"));
        let s: AppSettings = serde_json::from_value(v).unwrap();
        assert!(!s.gemini_bridge_relay_enabled);
        assert!(s.gemini_bridge_relay_auto_switch);
        assert_eq!(s.gemini_bridge_relay_observer_read, "allow");
        assert_eq!(s.gemini_bridge_relay_cooldown_minutes, 300);
        let st: RelayState = serde_json::from_str("{}").unwrap();
        assert_eq!(st.phase, RelayPhase::Idle);
    }

    // ---------- U10 关闭还原 ----------

    #[tokio::test]
    async fn u10_disable_restores_snapshot() {
        let host = mock4();
        let original = build_policy(PolicyRole::Holder, P4, &[], true, "allow");
        host.set_policy(P4, "proj-b", original.clone());
        let mut st = mapped_state();
        assert_eq!(capture_pre_relay_snapshot(&host, &mut st).await.unwrap(), 1);
        switch_holder(
            &host,
            &mut st,
            Some("acc1".into()),
            SwitchReason::Manual,
            &cfg(),
            1,
            |_| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(host.policy(P4, "proj-b").unwrap()["write"], "deny");
        restore_pre_relay(&host, &mut st).await.unwrap();
        assert!(
            policy_matches(&host.policy(P4, "proj-b").unwrap(), &original),
            "快照内的策略原样还原"
        );
        let restored = host.policy(A1, "proj-a").unwrap();
        assert_eq!(restored["read"], "deny");
        assert_eq!(restored["command"], "ask", "快照外的写回上游隐式默认");
        assert!(st.pre_relay_snapshot.is_none() && st.holder_account_id.is_none());
    }
}
