use std::collections::{HashMap, HashSet};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::Value;

use crate::bridge::upstream::parse_upstream_url;
use crate::core::models::{
    AccountRecord, BRIDGE_PORT_MAX, BRIDGE_PORT_MIN, BridgeMode, BrowserRegistrySummary,
    DeviceProfile, OAuthToken, ProxyNode,
};
use crate::core::storage::Store;

/// 已知已清退或标记离线特征，导入时自动标红禁用防误用。
fn detect_risky_upstream(_url: &str, name: &str, retired: bool) -> Option<&'static str> {
    if retired {
        return Some("已在代理台账中标记清退，默认禁用");
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains("retired") || lower.ends_with("-down") {
        return Some("节点名称标记为离线/清退，已默认禁用");
    }
    None
}

#[derive(Deserialize)]
struct LegacyRelayEntry {
    listen: Option<u16>,
    proxy: String,
    hop: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserRegistryFile {
    proxies: HashMap<String, BrowserRegistryProxy>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserRegistryProxy {
    listen_port: u16,
    upstream: String,
    #[serde(default)]
    hop: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    nature: Option<String>,
    #[serde(default)]
    external_relay: Option<String>,
    #[serde(default)]
    default_country: Option<String>,
    #[serde(default)]
    retired: Option<bool>,
    #[serde(default)]
    last_probe: Option<BrowserRegistryProbe>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserRegistryProbe {
    #[serde(default)]
    exit_ip: Option<String>,
    #[serde(default)]
    latency_ms: Option<u64>,
    #[serde(default)]
    country_code: Option<String>,
    #[serde(default)]
    isp: Option<String>,
}

/// 快速扫描指定外部浏览器台账 `registry.json` 并统计此刻正在本机监听的 108XX 桥接端口数。
pub fn detect_browser_registry(path: &Path) -> BrowserRegistrySummary {
    let now = chrono::Utc::now().timestamp();
    let path_str = path.display().to_string();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BrowserRegistrySummary {
            registry_path: path_str,
            exists: false,
            total_nodes: 0,
            active_108xx_ports: 0,
            detected_at: now,
        };
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(reg) = serde_json::from_str::<BrowserRegistryFile>(trimmed) else {
        return BrowserRegistrySummary {
            registry_path: path_str,
            exists: true,
            total_nodes: 0,
            active_108xx_ports: 0,
            detected_at: now,
        };
    };

    let total_nodes = reg.proxies.len();
    let mut active_108xx_ports = 0usize;
    for p in reg.proxies.values() {
        let addr = SocketAddr::from(([127, 0, 0, 1], p.listen_port));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(25)).is_ok() {
            active_108xx_ports += 1;
        }
    }

    BrowserRegistrySummary {
        registry_path: path_str,
        exists: true,
        total_nodes,
        active_108xx_ports,
        detected_at: now,
    }
}

/// 一键同步外部浏览器台账 `registry.json` 的桥接配置（保留名称/地区/ISP/性质/实测IP 与 108XX 原端口）。
/// 返回 `(新增数, 更新数, 风险拦截告警列表)`，且已存在节点原地更新元数据不破坏账号 1:1 绑定。
pub fn import_from_browser_registry(
    store: &Store,
    path: &Path,
    mode: BridgeMode,
    default_hop: Option<&str>,
) -> Result<(usize, usize, Vec<String>)> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("读取外部代理台账失败: {}", path.display()))?;
    import_browser_registry_str(store, &raw, mode, default_hop)
}

pub fn import_browser_registry_str(
    store: &Store,
    raw: &str,
    mode: BridgeMode,
    default_hop: Option<&str>,
) -> Result<(usize, usize, Vec<String>)> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    let reg: BrowserRegistryFile =
        serde_json::from_str(trimmed).context("解析代理台账 JSON (registry.json) 失败")?;

    let mut entries: Vec<BrowserRegistryProxy> = reg.proxies.into_values().collect();
    entries.sort_by_key(|e| e.listen_port);

    let existing = store.list_proxies()?;
    let mut by_upstream: HashMap<String, ProxyNode> = existing
        .iter()
        .map(|p| (p.upstream_url.trim().to_string(), p.clone()))
        .collect();
    let mut used_ports: HashSet<u16> = existing.iter().map(|p| p.local_port).collect();

    let mut alloc_port = || -> Result<u16> {
        for p in BRIDGE_PORT_MIN..=BRIDGE_PORT_MAX {
            if !used_ports.contains(&p) {
                used_ports.insert(p);
                return Ok(p);
            }
        }
        bail!("10900-10999 端口段已用尽")
    };

    let mut added = 0usize;
    let mut updated = 0usize;
    let mut warnings = Vec::new();

    for e in entries {
        let upstream = e.upstream.trim().to_string();
        if parse_upstream_url(&upstream).is_err() {
            warnings.push(format!("跳过无效上游 (:{})", e.listen_port));
            continue;
        }
        let name = e
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("relay-{}", e.listen_port));
        let retired = e.retired.unwrap_or(false);
        let risk = detect_risky_upstream(&upstream, &name, retired);
        let hk_known: Option<bool> = None;
        let hop = e
            .hop
            .filter(|s| !s.trim().is_empty())
            .or_else(|| default_hop.filter(|s| !s.trim().is_empty()).map(str::to_string));

        let probe_exit = e
            .last_probe
            .as_ref()
            .and_then(|p| p.exit_ip.clone())
            .filter(|s| !s.trim().is_empty() && !s.contains("已清退"));
        let country = e
            .last_probe
            .as_ref()
            .and_then(|p| p.country_code.clone())
            .filter(|s| !s.trim().is_empty())
            .or(e.default_country.filter(|s| !s.trim().is_empty()));
        let isp = e
            .last_probe
            .as_ref()
            .and_then(|p| p.isp.clone())
            .filter(|s| !s.trim().is_empty());
        let latency = e.last_probe.as_ref().and_then(|p| p.latency_ms);
        let nature = e.nature.unwrap_or_default();
        if let Some(msg) = risk {
            warnings.push(format!("{name}: {msg}"));
        }

        if let Some(mut old) = by_upstream.get(&upstream).cloned() {
            old.name = name;
            old.local_hop = hop;
            old.external_port = Some(e.listen_port);
            old.bridge_mode = mode;
            if !nature.is_empty() {
                old.nature = nature;
            }
            if country.is_some() {
                old.country_code = country;
            }
            if isp.is_some() {
                old.isp = isp;
            }
            if e.external_relay.is_some() {
                old.external_relay = e.external_relay;
            }
            if old.last_egress_ip.is_none() {
                old.last_egress_ip = probe_exit;
            }
            if old.last_latency_ms.is_none() {
                old.last_latency_ms = latency;
            }
            if let Some(hk) = hk_known {
                old.hk_redirected = Some(hk);
            }
            if let Some(msg) = risk {
                old.enabled = false;
                old.notes = msg.to_string();
            }
            old.source = "browser_registry".to_string();
            store.upsert_proxy(&old)?;
            by_upstream.insert(upstream, old);
            updated += 1;
        } else {
            let local_port = alloc_port()?;
            let node = ProxyNode {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                local_port,
                upstream_url: upstream.clone(),
                local_hop: hop,
                prefer_ipv6_local_dns: false,
                nature,
                enabled: risk.is_none(),
                bridge_mode: mode,
                external_port: Some(e.listen_port),
                country_code: country,
                isp,
                external_relay: e.external_relay,
                source: "browser_registry".to_string(),
                last_egress_ip: probe_exit,
                last_latency_ms: latency,
                hk_redirected: hk_known,
                last_checked_at: None,
                last_error: None,
                notes: risk.unwrap_or("").to_string(),
            };
            store.upsert_proxy(&node)?;
            by_upstream.insert(upstream, node);
            added += 1;
        }
    }

    Ok((added, updated, warnings))
}

/// 从外部 `registry.json`、`relays.json` 或多行代理文本导入出口节点到数据库。
pub fn import_proxies_from_text(
    store: &Store,
    raw: &str,
    default_hop: Option<&str>,
) -> Result<(usize, usize, Vec<String>)> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        bail!("导入内容为空");
    }

    // 自动识别外部浏览器台账 registry.json 格式
    if trimmed.starts_with('{') && trimmed.contains("\"proxies\"") {
        return import_browser_registry_str(store, trimmed, BridgeMode::Managed, default_hop);
    }

    let existing = store.list_proxies()?;
    let mut existing_upstreams: HashSet<String> = existing
        .iter()
        .map(|p| p.upstream_url.trim().to_string())
        .collect();
    let mut used_ports: HashSet<u16> = existing.iter().map(|p| p.local_port).collect();

    let mut alloc_port = || -> Result<u16> {
        for p in BRIDGE_PORT_MIN..=BRIDGE_PORT_MAX {
            if !used_ports.contains(&p) {
                used_ports.insert(p);
                return Ok(p);
            }
        }
        bail!("10900-10999 端口段已用尽")
    };

    let mut candidates: Vec<(String, String, Option<String>, Option<u16>, &'static str)> = Vec::new();
    let mut warnings = Vec::new();

    if trimmed.starts_with('[') {
        let entries: Vec<LegacyRelayEntry> =
            serde_json::from_str(trimmed).context("解析 relays.json 数组失败")?;
        for (idx, e) in entries.into_iter().enumerate() {
            let label = e.name.unwrap_or_else(|| {
                if let Some(lp) = e.listen {
                    format!("relay-{lp}")
                } else {
                    format!("relay-{}", idx + 1)
                }
            });
            let hop = e
                .hop
                .filter(|s| !s.trim().is_empty())
                .or_else(|| default_hop.filter(|s| !s.trim().is_empty()).map(str::to_string));
            candidates.push((label, e.proxy, hop, e.listen, "relays_json"));
        }
    } else {
        for (idx, line) in trimmed.lines().enumerate() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let (name, url) = if let Some((n, u)) = l.split_once('|') {
                (n.trim().to_string(), u.trim().to_string())
            } else {
                (format!("proxy-{}", idx + 1), l.to_string())
            };
            candidates.push((
                name,
                url,
                default_hop.filter(|s| !s.trim().is_empty()).map(str::to_string),
                None,
                "manual",
            ));
        }
    }

    let mut added = 0usize;
    let mut skipped = 0usize;

    for (name, url, hop, ext_port, src) in candidates {
        if parse_upstream_url(&url).is_err() {
            warnings.push(format!("跳过无效代理格式: {name}"));
            skipped += 1;
            continue;
        }
        if existing_upstreams.contains(url.trim()) {
            skipped += 1;
            continue;
        }
        let port = alloc_port()?;
        let risk = detect_risky_upstream(&url, &name, false);
        let enabled = risk.is_none();
        let notes = risk.unwrap_or("").to_string();
        if let Some(msg) = risk {
            warnings.push(format!("{name}: {msg}"));
        }
        let node = ProxyNode {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            local_port: port,
            upstream_url: url.trim().to_string(),
            local_hop: hop,
            prefer_ipv6_local_dns: false,
            nature: String::new(),
            enabled,
            bridge_mode: BridgeMode::Managed,
            external_port: ext_port,
            country_code: None,
            isp: None,
            external_relay: None,
            source: src.to_string(),
            last_egress_ip: None,
            last_latency_ms: None,
            hk_redirected: None,
            last_checked_at: None,
            last_error: None,
            notes,
        };
        store.upsert_proxy(&node)?;
        existing_upstreams.insert(node.upstream_url);
        added += 1;
    }

    Ok((added, skipped, warnings))
}

#[derive(Clone, Debug)]
pub struct ParsedImportAccount {
    pub email: String,
    pub name: Option<String>,
    pub token: OAuthToken,
    pub device_profile: Option<DeviceProfile>,
}

/// 解析多源历史账号 JSON（兼容 Antigravity Tools 账号文件、扁平数组、逐邮箱 JSON 及目录批量扫描）。
/// 严格仅落盘，不触发网络并发刷新。
pub fn parse_accounts_from_path(path: &Path) -> Result<Vec<ParsedImportAccount>> {
    let mut results = Vec::new();
    let mut seen_emails = HashSet::new();

    if path.is_dir() {
        for entry in std::fs::read_dir(path)
            .with_context(|| format!("读取目录失败: {}", path.display()))?
        {
            let entry = entry?;
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
            {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    if let Ok(parsed) = parse_accounts_from_json_str(&content) {
                        for item in parsed {
                            if seen_emails.insert(item.email.to_ascii_lowercase()) {
                                results.push(item);
                            }
                        }
                    }
                }
            }
        }
    } else if path.is_file() {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("读取文件失败: {}", path.display()))?;
        for item in parse_accounts_from_json_str(&content)? {
            if seen_emails.insert(item.email.to_ascii_lowercase()) {
                results.push(item);
            }
        }
    } else {
        bail!("路径不存在: {}", path.display());
    }

    Ok(results)
}

pub fn parse_accounts_from_json_str(content: &str) -> Result<Vec<ParsedImportAccount>> {
    let clean = content.trim_start_matches('\u{feff}').trim();
    let val: Value = serde_json::from_str(clean).context("JSON 语法解析失败")?;
    let mut out = Vec::new();
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(parsed) = extract_one_account(&item) {
                    out.push(parsed);
                }
            }
        }
        Value::Object(ref map) => {
            if let Some(Value::Array(arr)) = map.get("accounts") {
                for item in arr {
                    if let Some(parsed) = extract_one_account(item) {
                        out.push(parsed);
                    }
                }
            } else if let Some(parsed) = extract_one_account(&val) {
                out.push(parsed);
            }
        }
        _ => bail!("不支持的 JSON 顶层类型"),
    }
    Ok(out)
}

fn extract_one_account(v: &Value) -> Option<ParsedImportAccount> {
    let obj = v.as_object()?;
    let email = obj
        .get("email")
        .or_else(|| obj.get("id_token_email"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| s.contains('@'))?
        .to_string();

    let token_obj = obj.get("token").and_then(|t| t.as_object()).unwrap_or(obj);
    let refresh_token = token_obj
        .get("refresh_token")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let access_token = token_obj
        .get("access_token")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let id_token = token_obj
        .get("id_token")
        .or_else(|| obj.get("id_token"))
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let project_id = token_obj
        .get("project_id")
        .or_else(|| obj.get("project_id"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let oauth_client_key = token_obj
        .get("oauth_client_key")
        .and_then(|x| x.as_str())
        .map(str::to_string);

    let expiry_timestamp = token_obj
        .get("expiry_timestamp")
        .and_then(|x| x.as_i64())
        .or_else(|| {
            token_obj
                .get("expiry")
                .or_else(|| obj.get("expired"))
                .and_then(|x| x.as_str())
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.timestamp())
        })
        .unwrap_or(0);

    let name = obj
        .get("name")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);

    // 若原 Antigravity Tools 文件自带 device_profile，保留其桌面端指纹并补齐 agy_installation_id
    let device_profile = obj.get("device_profile").and_then(|dp| {
        let m = dp.get("machine_id")?.as_str()?.to_string();
        let mm = dp.get("mac_machine_id")?.as_str()?.to_string();
        let dd = dp.get("dev_device_id")?.as_str()?.to_string();
        let sqm = dp.get("sqm_id")?.as_str()?.to_string();
        let agy_id = dp
            .get("agy_installation_id")
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let hub_id = dp
            .get("hub_installation_id")
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        Some(DeviceProfile {
            machine_id: m,
            mac_machine_id: mm,
            dev_device_id: dd,
            sqm_id: sqm,
            agy_installation_id: agy_id,
            hub_installation_id: Some(hub_id),
        })
    });

    Some(ParsedImportAccount {
        email,
        name,
        token: OAuthToken {
            access_token,
            refresh_token,
            expiry_timestamp,
            id_token,
            project_id,
            oauth_client_key,
        },
        device_profile,
    })
}

/// 将解析出的账号批量写入 SQLite（已存在邮箱跳过或更新 token，绝不覆盖已有代理绑定与指纹）。
pub fn commit_imported_accounts(
    store: &Store,
    items: Vec<ParsedImportAccount>,
) -> Result<(usize, usize)> {
    let mut added = 0usize;
    let mut updated = 0usize;
    let now = chrono::Utc::now().timestamp();

    for item in items {
        if let Some(mut existing) = store.find_account_by_email(&item.email)? {
            existing.token.refresh_token = item.token.refresh_token;
            if !item.token.access_token.is_empty() {
                existing.token.access_token = item.token.access_token;
                existing.token.expiry_timestamp = item.token.expiry_timestamp;
            }
            if existing.token.project_id.is_none() {
                existing.token.project_id = item.token.project_id;
            }
            if existing.name.is_none() {
                existing.name = item.name;
            }
            store.upsert_account(&existing)?;
            updated += 1;
        } else {
            let rec = AccountRecord {
                id: uuid::Uuid::new_v4().to_string(),
                email: item.email,
                name: item.name,
                token: item.token,
                bound_proxy_id: None,
                browser_profile_dir: None,
                device_profile: item.device_profile.unwrap_or_else(DeviceProfile::generate),
                quota: None,
                disabled: false,
                disabled_reason: None,
                created_at: now,
                last_used_at: None,
                notes: String::new(),
                cli_alias: String::new(),
            };
            store.upsert_account(&rec)?;
            added += 1;
        }
    }
    Ok((added, updated))
}

/// 快速导入单条 `email + refresh_token`。
pub fn import_single_refresh_token(
    store: &Store,
    email: &str,
    refresh_token: &str,
    bound_proxy_id: Option<&str>,
) -> Result<AccountRecord> {
    let email = email.trim();
    let refresh_token = refresh_token.trim();
    if !email.contains('@') {
        bail!("请输入有效的邮箱地址");
    }
    if refresh_token.is_empty() {
        bail!("refresh_token 不能为空");
    }
    if let Some(pid) = bound_proxy_id {
        if store.get_proxy(pid)?.is_none() {
            return Err(anyhow!("所选出口代理不存在: {pid}"));
        }
    }
    let now = chrono::Utc::now().timestamp();
    let rec = AccountRecord {
        id: uuid::Uuid::new_v4().to_string(),
        email: email.to_string(),
        name: None,
        token: OAuthToken {
            access_token: String::new(),
            refresh_token: refresh_token.to_string(),
            expiry_timestamp: 0,
            id_token: None,
            project_id: None,
            oauth_client_key: Some("antigravity_enterprise".to_string()),
        },
        bound_proxy_id: bound_proxy_id.map(str::to_string),
        browser_profile_dir: None,
        device_profile: DeviceProfile::generate(),
        quota: None,
        disabled: false,
        disabled_reason: None,
        created_at: now,
        last_used_at: None,
        notes: String::new(),
        cli_alias: String::new(),
    };
    store.upsert_account(&rec)?;
    Ok(rec)
}

/// 从用户粘贴的任意常见格式中提取 `refresh_token`：
/// 支持纯 `1//...`、带前缀/分隔符的 `email|1//...` / `email 1//...`、以及含 `refresh_token` / `token.refresh_token` / `refreshToken` 的 JSON。
pub fn extract_refresh_token_input(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        bail!("请粘贴 refresh_token (1//...) 或 JSON 凭证");
    }

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if let Some(rt) = find_refresh_token_in_json(&v) {
                return Ok(rt);
            }
        }
    }

    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        // 优先抓标准 Google OAuth refresh_token 片段（以 1// 开头）
        for tok in l.split(|c: char| c.is_whitespace() || matches!(c, '|' | ',' | ';' | '"' | '\'')) {
            let clean = tok.trim();
            if clean.starts_with("1//") && clean.len() > 16 {
                return Ok(clean.to_string());
            }
            if let Some((_, rhs)) = clean.split_once('=') {
                let r = rhs.trim().trim_matches('"').trim_matches('\'');
                if r.starts_with("1//") && r.len() > 16 {
                    return Ok(r.to_string());
                }
            }
        }
    }

    // 兜底：若用户贴的是单段无空格 token（非标准前缀但合法非空）
    if !trimmed.contains(char::is_whitespace) && trimmed.len() >= 16 && !trimmed.contains('{') {
        return Ok(trimmed.to_string());
    }

    bail!("未能识别有效的 refresh_token，请粘贴 1//... 或包含 refresh_token 字段的 JSON")
}

fn find_refresh_token_in_json(v: &Value) -> Option<String> {
    match v {
        Value::Object(map) => {
            for key in ["refresh_token", "refreshToken"] {
                if let Some(s) = map.get(key).and_then(Value::as_str) {
                    let t = s.trim();
                    if !t.is_empty() {
                        return Some(t.to_string());
                    }
                }
            }
            if let Some(tok) = map.get("token") {
                if let Some(found) = find_refresh_token_in_json(tok) {
                    return Some(found);
                }
            }
            for child in map.values() {
                if let Some(found) = find_refresh_token_in_json(child) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(find_refresh_token_in_json),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_multiple_account_formats() {
        // 1. 数组导出
        let s1 = r#"[{"email":"a@gmail.com","refresh_token":"1//aaa"}]"#;
        let r1 = parse_accounts_from_json_str(s1).unwrap();
        assert_eq!(r1.len(), 1);
        assert_eq!(r1[0].email, "a@gmail.com");

        // 2. Antigravity Tools 嵌套结构
        let s2 = r#"{
            "email":"b@gmail.com",
            "name":"User B",
            "token":{"access_token":"ya29.x","refresh_token":"1//bbb","expiry_timestamp":1800000000,"project_id":"p-1"}
        }"#;
        let r2 = parse_accounts_from_json_str(s2).unwrap();
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].token.project_id.as_deref(), Some("p-1"));

        // 3. 逐邮箱平铺结构
        let s3 = r#"{"email":"c@gmail.com","access_token":"ya29.c","refresh_token":"1//ccc","expired":"2026-12-03T12:00:00Z"}"#;
        let r3 = parse_accounts_from_json_str(s3).unwrap();
        assert_eq!(r3.len(), 1);
        assert!(r3[0].token.expiry_timestamp > 0);
    }

    #[test]
    fn extract_refresh_token_handles_raw_json_and_delimited_lines() {
        assert_eq!(
            extract_refresh_token_input("1//0gABCDEFGHIJKLMNOPQRSTUV").unwrap(),
            "1//0gABCDEFGHIJKLMNOPQRSTUV"
        );
        assert_eq!(
            extract_refresh_token_input("user@gmail.com|1//0gABCDEFGHIJKLMNOPQRSTUV").unwrap(),
            "1//0gABCDEFGHIJKLMNOPQRSTUV"
        );
        assert_eq!(
            extract_refresh_token_input(
                r#"{"token":{"refresh_token":"1//0gJSONTOKEN1234567890"}}"#
            )
            .unwrap(),
            "1//0gJSONTOKEN1234567890"
        );
        assert!(extract_refresh_token_input("not a valid token").is_err());
    }
}
