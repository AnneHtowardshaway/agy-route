pub mod listener;
pub mod probe;
pub mod split;
pub mod upstream;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, RwLock, watch};
use tokio::time::timeout;

use crate::bridge::listener::{
    BridgeStats, BridgeStatusSnapshot, IdeRouteEntry, IdeRouterSnapshot, spawn_bridge_listener,
    spawn_ide_router_listener,
};
use crate::bridge::split::IdeSplitPolicy;
use crate::core::models::{BridgeMode, HopStatus, ProxyNode};

struct RunningEntry {
    fingerprint: String,
    local_port: u16,
    stop_tx: watch::Sender<bool>,
    stats: Arc<BridgeStats>,
}

struct RunningIdeRouter {
    port: u16,
    stop_tx: watch::Sender<bool>,
    stats: Arc<BridgeStats>,
}

fn node_fingerprint(node: &ProxyNode) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{:?}",
        node.bridge_mode.as_str(),
        node.local_port,
        node.external_port.unwrap_or(0),
        node.upstream_url,
        node.local_hop.as_deref().unwrap_or(""),
        node.prefer_ipv6_local_dns,
        node.hk_redirected
    )
}

/// 异步探测本地回环端口是否正在监听（用于 External 复用端口检测与 hop 探活，零外网流量）。
pub async fn check_local_port_open(host: &str, port: u16, timeout_ms: u64) -> Option<u64> {
    let start = Instant::now();
    match timeout(
        Duration::from_millis(timeout_ms),
        TcpStream::connect((host, port)),
    )
    .await
    {
        Ok(Ok(_)) => Some(start.elapsed().as_millis() as u64),
        _ => None,
    }
}

/// 探测本机前置跳板（如 `127.0.0.1:10808` xray）的实时存活状态与回环延迟。
pub async fn probe_hop_status(raw_addr: &str) -> HopStatus {
    let trimmed = raw_addr.trim();
    let checked_at = chrono::Utc::now().timestamp();
    if trimmed.is_empty() {
        return HopStatus {
            addr: "直连（未配置前置 hop）".into(),
            online: true,
            latency_ms: Some(0),
            checked_at,
        };
    }

    let (host, port) = if trimmed.contains("://") {
        match url::Url::parse(trimmed) {
            Ok(u) => (
                u.host_str().unwrap_or("127.0.0.1").to_string(),
                u.port().unwrap_or(10808),
            ),
            Err(_) => ("127.0.0.1".to_string(), 10808),
        }
    } else if let Some((h, p)) = trimmed.rsplit_once(':') {
        (h.to_string(), p.parse::<u16>().unwrap_or(10808))
    } else {
        (trimmed.to_string(), 10808)
    };

    let latency_ms = check_local_port_open(&host, port, 180).await;
    HopStatus {
        addr: format!("{host}:{port}"),
        online: latency_ms.is_some(),
        latency_ms,
        checked_at,
    }
}

/// 探测到的常见本机代理客户端监听端口（用于设置页一键填入前置跳板）。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LocalProxyCandidate {
    pub addr: String,
    pub label: String,
    pub latency_ms: u64,
}

/// 并发探测常见本机代理客户端端口（Clash Verge / Clash / v2rayN / Xray / Sing-box / 通用 SOCKS5），零外网流量。
pub async fn detect_local_proxy_candidates() -> Vec<LocalProxyCandidate> {
    const COMMON_PORTS: &[(u16, &str)] = &[
        (7897, "Clash Verge / Mihomo"),
        (7890, "Clash / CFW"),
        (10808, "v2rayN / Xray SOCKS5"),
        (10809, "v2rayN HTTP"),
        (20170, "v2rayA / Sing-box SOCKS5"),
        (20171, "v2rayA / Sing-box HTTP"),
        (1080, "通用 SOCKS5"),
    ];
    let mut handles = Vec::with_capacity(COMMON_PORTS.len());
    for &(port, label) in COMMON_PORTS {
        handles.push(tokio::spawn(async move {
            check_local_port_open("127.0.0.1", port, 120)
                .await
                .map(|latency_ms| LocalProxyCandidate {
                    addr: format!("127.0.0.1:{port}"),
                    label: label.to_string(),
                    latency_ms,
                })
        }));
    }
    let mut found = Vec::new();
    for h in handles {
        if let Ok(Some(cand)) = h.await {
            found.push(cand);
        }
    }
    found
}

/// 多路本地常驻双协议桥接管理器（支持 Managed 109XX 独立托管 + External 108XX 复用探活 + IDE 动态路由口 18921）。
#[derive(Clone, Default)]
pub struct BridgeManager {
    running: Arc<Mutex<HashMap<String, RunningEntry>>>,
    ide_router: Arc<Mutex<Option<RunningIdeRouter>>>,
    ide_route_target: Arc<RwLock<Option<IdeRouteEntry>>>,
    ide_split_policy: Arc<RwLock<IdeSplitPolicy>>,
    ide_generation: Arc<AtomicU64>,
}

impl BridgeManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 确保 IDE 专属动态路由口（默认 127.0.0.1:18921）常驻监听；端口号变化时热重启监听。
    pub async fn ensure_ide_router_running(&self, port: u16) -> Result<u16> {
        {
            let mut guard = self.ide_router.lock().await;
            if let Some(ref existing) = *guard {
                if existing.port == port {
                    return Ok(existing.port);
                }
                let _ = existing.stop_tx.send(true);
                *guard = None;
            }
        }
        tokio::task::yield_now().await;

        let (stop_tx, stats, actual_port) = spawn_ide_router_listener(
            port,
            self.ide_route_target.clone(),
            self.ide_split_policy.clone(),
        )
        .await?;
        let mut guard = self.ide_router.lock().await;
        *guard = Some(RunningIdeRouter {
            port: actual_port,
            stop_tx,
            stats,
        });
        Ok(actual_port)
    }

    /// 热更新 IDE 动态路由 (:18921) 的出站分流策略（无需重启 Antigravity 立即生效）。
    pub async fn set_ide_split_policy(&self, policy: IdeSplitPolicy) {
        let mut slot = self.ide_split_policy.write().await;
        *slot = policy;
    }

    /// 原子切换 IDE 动态路由口指向目标账号的专属出口，并立即断开上一代残留连接。
    pub async fn set_ide_route(
        &self,
        account_id: &str,
        account_email: &str,
        node: ProxyNode,
    ) -> Result<u64> {
        if !node.enabled {
            bail!("出口节点 {} 已被禁用，拒绝绑定至 IDE 路由", node.name);
        }
        if node.hk_redirected == Some(true) {
            bail!("出口节点 {} 已被标记送中，拒绝绑定至 IDE 路由", node.name);
        }
        let generation = self.ide_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (cancel_tx, _) = watch::channel(false);
        let new_entry = IdeRouteEntry {
            account_id: account_id.to_string(),
            account_email: account_email.to_string(),
            node,
            generation,
            cancel_tx,
        };
        let old = {
            let mut slot = self.ide_route_target.write().await;
            slot.replace(new_entry)
        };
        if let Some(prev) = old {
            let _ = prev.cancel_tx.send(true);
        }
        // 清理上一次错误提示（如果有）
        if let Some(ref router) = *self.ide_router.lock().await {
            let mut err_slot = router.stats.last_error.write().await;
            *err_slot = None;
        }
        Ok(generation)
    }

    /// 清空 IDE 动态路由（进入 Fail-Closed 拒连态）并主动断开现有连接。
    pub async fn clear_ide_route(&self) {
        let old = {
            let mut slot = self.ide_route_target.write().await;
            slot.take()
        };
        if let Some(prev) = old {
            let _ = prev.cancel_tx.send(true);
        }
    }

    /// 刷新当前 IDE 动态路由中的节点配置（例如编辑出口参数或禁用/送中标记变更后立即生效）。
    pub async fn refresh_ide_route_from_nodes(&self, nodes: &[ProxyNode]) {
        let current = self.ide_route_target.read().await.clone();
        let Some(entry) = current else { return };
        match nodes.iter().find(|n| n.id == entry.node.id) {
            Some(updated) if updated.enabled && updated.hk_redirected != Some(true) => {
                if node_fingerprint(updated) != node_fingerprint(&entry.node)
                    || updated.last_egress_ip != entry.node.last_egress_ip
                {
                    let _ = self
                        .set_ide_route(&entry.account_id, &entry.account_email, updated.clone())
                        .await;
                }
            }
            _ => {
                self.clear_ide_route().await;
            }
        }
    }

    /// 返回当前 IDE 动态路由端口的实时运行与流量快照。
    pub async fn ide_router_snapshot(&self, configured_port: u16) -> IdeRouterSnapshot {
        let route = self.ide_route_target.read().await.clone();
        let policy = self.ide_split_policy.read().await.clone();
        let router_guard = self.ide_router.lock().await;
        let mut snap = IdeRouterSnapshot {
            port: router_guard
                .as_ref()
                .map(|r| r.port)
                .unwrap_or(configured_port),
            listening: router_guard.is_some(),
            route_mode: policy.mode,
            split_fallback: policy.fallback,
            ..Default::default()
        };
        if let Some(ref entry) = route {
            snap.account_id = Some(entry.account_id.clone());
            snap.account_email = Some(entry.account_email.clone());
            snap.proxy_id = Some(entry.node.id.clone());
            snap.proxy_name = Some(entry.node.name.clone());
            snap.proxy_port = Some(entry.node.effective_port());
            snap.egress_ip = entry.node.last_egress_ip.clone();
            snap.generation = entry.generation;
        }
        if let Some(ref router) = *router_guard {
            snap.active_conns = router.stats.active_conns.load(Ordering::Relaxed);
            snap.total_conns = router.stats.total_conns.load(Ordering::Relaxed);
            snap.failed_conns = router.stats.failed_conns.load(Ordering::Relaxed);
            snap.split_account_conns = router.stats.split_account_conns.load(Ordering::Relaxed);
            snap.split_bypass_conns = router.stats.split_bypass_conns.load(Ordering::Relaxed);
            snap.bytes_tx = router.stats.bytes_tx.load(Ordering::Relaxed);
            snap.bytes_rx = router.stats.bytes_rx.load(Ordering::Relaxed);
            snap.last_error = router.stats.last_error.read().await.clone();
            snap.recent_hosts = router
                .stats
                .recent_hosts
                .read()
                .await
                .iter()
                .cloned()
                .collect();
        }
        snap
    }

    /// 判断当前进程内的 `BridgeManager` 是否自己托管着指定端口的 IDE 动态路由器。
    pub async fn has_local_ide_router(&self, port: u16) -> bool {
        let guard = self.ide_router.lock().await;
        guard.as_ref().is_some_and(|r| r.port == port)
    }

    /// 同步所有已启用且未送中的 Managed 出口节点：未变更的端口保持零中断运行，新增/变更/送中/切为 External 的端口热启停并切断旧连接。
    pub async fn sync_nodes(&self, nodes: &[ProxyNode]) -> Vec<(String, Result<u16>)> {
        let mut results = Vec::new();
        let wanted: HashMap<String, &ProxyNode> = nodes
            .iter()
            .filter(|n| {
                n.enabled
                    && n.bridge_mode == BridgeMode::Managed
                    && n.hk_redirected != Some(true)
            })
            .map(|n| (n.id.clone(), n))
            .collect();

        // 1. 停止不再存在、已禁用、切为 External 或配置发生变化的旧监听
        {
            let mut map = self.running.lock().await;
            let to_stop: Vec<String> = map
                .iter()
                .filter(|(id, entry)| match wanted.get(*id) {
                    None => true,
                    Some(node) => node_fingerprint(node) != entry.fingerprint,
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in to_stop {
                if let Some(entry) = map.remove(&id) {
                    let _ = entry.stop_tx.send(true);
                }
            }
        }

        tokio::task::yield_now().await;

        // 2. 启动尚未监听的目标 Managed 节点
        for (id, node) in wanted {
            let already = {
                let map = self.running.lock().await;
                map.get(&id).map(|e| e.local_port)
            };
            if let Some(port) = already {
                results.push((id, Ok(port)));
                continue;
            }
            match spawn_bridge_listener(node.clone()).await {
                Ok((stop_tx, stats, actual_port)) => {
                    let mut map = self.running.lock().await;
                    map.insert(
                        id.clone(),
                        RunningEntry {
                            fingerprint: node_fingerprint(node),
                            local_port: actual_port,
                            stop_tx,
                            stats,
                        },
                    );
                    results.push((id, Ok(actual_port)));
                }
                Err(e) => {
                    results.push((id, Err(e)));
                }
            }
        }
        results
    }

    /// 确保单个指定节点可用：Managed 模式确保 109XX 监听在线；External 模式实时校验外部端口存活（绝不回退直连，送中节点 Fail-Closed 阻断）。
    pub async fn ensure_node_running(&self, node: &ProxyNode) -> Result<u16> {
        if !node.enabled {
            return Err(anyhow!("出口节点 {} 已被禁用", node.name));
        }
        if node.hk_redirected == Some(true) {
            return Err(anyhow!(
                "出口节点 {} 已检测为送中（HK 重定向），已 Fail-Closed 阻断启动",
                node.name
            ));
        }

        if node.bridge_mode == BridgeMode::External {
            let port = node.effective_port();
            if check_local_port_open("127.0.0.1", port, 300).await.is_some() {
                return Ok(port);
            }
            bail!(
                "外部桥接端口 127.0.0.1:{port}（节点 {}）未监听：请确认外部桥接服务在线，或在「代理桥」中将该节点切换为「内置双协议托管 (109XX)」模式",
                node.name
            );
        }

        let fp = node_fingerprint(node);
        {
            let mut map = self.running.lock().await;
            if let Some(entry) = map.get(&node.id) {
                if entry.fingerprint == fp {
                    return Ok(entry.local_port);
                }
                let _ = entry.stop_tx.send(true);
                map.remove(&node.id);
            }
        }
        tokio::task::yield_now().await;

        let (stop_tx, stats, actual_port) = spawn_bridge_listener(node.clone()).await?;
        let mut map = self.running.lock().await;
        map.insert(
            node.id.clone(),
            RunningEntry {
                fingerprint: fp,
                local_port: actual_port,
                stop_tx,
                stats,
            },
        );
        Ok(actual_port)
    }

    pub async fn stop_all(&self) {
        self.clear_ide_route().await;
        if let Some(router) = self.ide_router.lock().await.take() {
            let _ = router.stop_tx.send(true);
        }
        let mut map = self.running.lock().await;
        for (_, entry) in map.drain() {
            let _ = entry.stop_tx.send(true);
        }
    }

    /// 获取全部 Managed 托管中端口的运行态与实时流量/域名快照。
    pub async fn status_snapshots(&self) -> Vec<BridgeStatusSnapshot> {
        let map = self.running.lock().await;
        let mut list = Vec::with_capacity(map.len());
        for (id, entry) in map.iter() {
            let last_error = entry.stats.last_error.read().await.clone();
            let recent_hosts = entry.stats.recent_hosts.read().await.iter().cloned().collect();
            list.push(BridgeStatusSnapshot {
                proxy_id: id.clone(),
                local_port: entry.local_port,
                bridge_mode: BridgeMode::Managed,
                listening: true,
                active_conns: entry.stats.active_conns.load(Ordering::Relaxed),
                total_conns: entry.stats.total_conns.load(Ordering::Relaxed),
                failed_conns: entry.stats.failed_conns.load(Ordering::Relaxed),
                bytes_tx: entry.stats.bytes_tx.load(Ordering::Relaxed),
                bytes_rx: entry.stats.bytes_rx.load(Ordering::Relaxed),
                last_error,
                recent_hosts,
            });
        }
        list.sort_by_key(|s| s.local_port);
        list
    }

    /// 合并 Managed 运行态与 External 外部端口实时探活态，返回全量节点的桥接状态快照。
    pub async fn status_snapshots_for(&self, nodes: &[ProxyNode]) -> Vec<BridgeStatusSnapshot> {
        let mut list = self.status_snapshots().await;
        for node in nodes {
            if node.bridge_mode == BridgeMode::External && node.enabled {
                let port = node.effective_port();
                let open = check_local_port_open("127.0.0.1", port, 120).await.is_some();
                list.push(BridgeStatusSnapshot {
                    proxy_id: node.id.clone(),
                    local_port: port,
                    bridge_mode: BridgeMode::External,
                    listening: open,
                    active_conns: 0,
                    total_conns: 0,
                    failed_conns: 0,
                    bytes_tx: 0,
                    bytes_rx: 0,
                    last_error: if open {
                        None
                    } else {
                        Some(format!("外部端口 127.0.0.1:{port} 未监听"))
                    },
                    recent_hosts: Vec::new(),
                });
            }
        }
        list.sort_by_key(|s| s.local_port);
        list
    }
}
