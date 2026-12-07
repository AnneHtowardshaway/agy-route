use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use reqwest::{Client, Proxy, redirect::Policy};

use crate::core::models::{ProbeResult, ProxyNode};

/// 构建严格绑定至指定本地桥接端口的纯净 HTTP Client（禁用系统代理回退，杜绝直连泄露）。
pub fn build_bound_http_client(local_port: u16, timeout_secs: u64) -> Result<Client> {
    let proxy_url = format!("http://127.0.0.1:{local_port}");
    let proxy = Proxy::all(&proxy_url)
        .map_err(|e| anyhow!("构造本地代理 {proxy_url} 失败: {e}"))?;
    Client::builder()
        .no_proxy()
        .proxy(proxy)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| anyhow!("构建 HTTP Client 失败: {e}"))
}

/// 按需对单个出口节点执行出口 IP、延迟、Google 送中（searchdomaincheck）、OAuth 与 SOCKS5 双协议连通性探测。
pub async fn probe_node_via_bridge(node: &ProxyNode) -> ProbeResult {
    let checked_at = chrono::Utc::now().timestamp();
    let effective_port = node.effective_port();
    let proxy_url = format!("http://127.0.0.1:{effective_port}");

    let client = match Proxy::all(&proxy_url).and_then(|p| {
        Client::builder()
            .no_proxy()
            .proxy(p)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15))
            .build()
    }) {
        Ok(c) => c,
        Err(e) => {
            return ProbeResult {
                proxy_id: node.id.clone(),
                local_port: effective_port,
                ok: false,
                egress_ip: None,
                latency_ms: None,
                hk_redirected: None,
                google_oauth_ok: false,
                socks5_ok: None,
                detail: format!("客户端构建失败: {e}"),
                checked_at,
            };
        }
    };

    // 1. 实测公网出口 IP 与延迟（HTTP CONNECT 路径）
    let start = Instant::now();
    let egress_ip = match client.get("https://api64.ipify.org").send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await.unwrap_or_default().trim().to_string();
            if text.is_empty() { None } else { Some(text) }
        }
        Ok(resp) => {
            return ProbeResult {
                proxy_id: node.id.clone(),
                local_port: effective_port,
                ok: false,
                egress_ip: None,
                latency_ms: Some(start.elapsed().as_millis() as u64),
                hk_redirected: None,
                google_oauth_ok: false,
                socks5_ok: None,
                detail: format!("api64.ipify.org 返回 HTTP {}", resp.status()),
                checked_at,
            };
        }
        Err(e) => {
            return ProbeResult {
                proxy_id: node.id.clone(),
                local_port: effective_port,
                ok: false,
                egress_ip: None,
                latency_ms: None,
                hk_redirected: None,
                google_oauth_ok: false,
                socks5_ok: None,
                detail: format!("出口探测连接失败: {e}"),
                checked_at,
            };
        }
    };
    let latency_ms = start.elapsed().as_millis() as u64;

    // 2. Google 送中精准检测：访问 searchdomaincheck，302 跳转 google.com.hk 即实锤送中
    let (hk_redirected, hk_note) = match client
        .get("https://www.google.com/searchdomaincheck")
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if (300..400).contains(&status)
                && (loc.contains("google.com.hk") || loc.contains("hkredirect"))
            {
                (Some(true), format!("已送中 (HTTP {status} -> .hk)"))
            } else {
                (Some(false), format!("未送中 (HTTP {status})"))
            }
        }
        Err(e) => (None, format!("送中检测超时/失败: {e}")),
    };

    // 3. Google OAuth 端点可达性校验
    let google_oauth_ok = client
        .get("https://oauth2.googleapis.com")
        .send()
        .await
        .is_ok();

    // 4. 同端口 SOCKS5h 双协议验证（确认 Camoufox/curl 复用同一桥接端口同样畅通）
    let socks5_url = format!("socks5h://127.0.0.1:{effective_port}");
    let socks5_ok = match Proxy::all(&socks5_url).and_then(|p| {
        Client::builder()
            .no_proxy()
            .proxy(p)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(10))
            .build()
    }) {
        Ok(sc) => Some(sc.get("https://api64.ipify.org").send().await.is_ok()),
        Err(_) => Some(false),
    };

    let ip_disp = egress_ip.as_deref().unwrap_or("-");
    let ok = egress_ip.is_some() && google_oauth_ok;
    let proto_note = if socks5_ok == Some(true) {
        "HTTP+SOCKS5 双协议✓"
    } else {
        "HTTP✓ / SOCKS5异常"
    };
    let detail = format!(
        "出口 {ip_disp} · {latency_ms}ms · {hk_note} · OAuth {} · {proto_note}",
        if google_oauth_ok { "可达" } else { "不可达" }
    );

    ProbeResult {
        proxy_id: node.id.clone(),
        local_port: effective_port,
        ok,
        egress_ip,
        latency_ms: Some(latency_ms),
        hk_redirected,
        google_oauth_ok,
        socks5_ok,
        detail,
        checked_at,
    }
}
