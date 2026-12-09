use agy_route::bridge::BridgeManager;
use agy_route::core::models::{BridgeMode, ProxyNode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 本地模拟一个最简 SOCKS5 服务端（仅支持无认证 + IPv4/域名 CONNECT）与目标回显服务，
/// 验证 `BridgeManager` 同一监听端口同时支持 HTTP CONNECT 与 SOCKS5 转发，且上游挂掉时绝不回退直连。
#[tokio::test]
async fn dual_protocol_bridge_and_no_direct_fallback() {
    // 1. 目标回显 TCP 服务
    let echo_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_port = echo_srv.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = echo_srv.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf).await {
                    let _ = s.write_all(&buf[..n]).await;
                }
            });
        }
    });

    // 2. 模拟远端 SOCKS5 上游（带账密认证 user:pass）
    let socks_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socks_port = socks_srv.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut c, _)) = socks_srv.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut hdr = [0u8; 2];
                if c.read_exact(&mut hdr).await.is_err() {
                    return;
                }
                let mut methods = vec![0u8; hdr[1] as usize];
                if c.read_exact(&mut methods).await.is_err() {
                    return;
                }
                // 要求账密认证
                let _ = c.write_all(&[0x05, 0x02]).await;
                let mut auth_ver = [0u8; 2];
                if c.read_exact(&mut auth_ver).await.is_err() {
                    return;
                }
                let mut u = vec![0u8; auth_ver[1] as usize];
                let _ = c.read_exact(&mut u).await;
                let mut plen = [0u8; 1];
                let _ = c.read_exact(&mut plen).await;
                let mut p = vec![0u8; plen[0] as usize];
                let _ = c.read_exact(&mut p).await;
                if u != b"u1" || p != b"p1" {
                    let _ = c.write_all(&[0x01, 0x01]).await;
                    return;
                }
                let _ = c.write_all(&[0x01, 0x00]).await;

                let mut req = [0u8; 4];
                if c.read_exact(&mut req).await.is_err() {
                    return;
                }
                let host = match req[3] {
                    0x01 => {
                        let mut ip = [0u8; 4];
                        let _ = c.read_exact(&mut ip).await;
                        std::net::Ipv4Addr::from(ip).to_string()
                    }
                    0x03 => {
                        let mut l = [0u8; 1];
                        let _ = c.read_exact(&mut l).await;
                        let mut d = vec![0u8; l[0] as usize];
                        let _ = c.read_exact(&mut d).await;
                        String::from_utf8_lossy(&d).to_string()
                    }
                    _ => return,
                };
                let mut pb = [0u8; 2];
                let _ = c.read_exact(&mut pb).await;
                let port = u16::from_be_bytes(pb);

                if let Ok(mut target) = tokio::net::TcpStream::connect((host.as_str(), port)).await {
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    let _ = tokio::io::copy_bidirectional(&mut c, &mut target).await;
                }
            });
        }
    });

    // 3. 启动本地桥接（无 hop，指向模拟 SOCKS5 上游，端口传 0 由内核分配临时空闲端口）
    let mgr = BridgeManager::new();
    let node = ProxyNode {
        id: "mock-1".into(),
        name: "mock".into(),
        local_port: 0,
        upstream_url: format!("socks5://u1:p1@127.0.0.1:{socks_port}"),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "mock".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: None,
        country_code: Some("US".into()),
        isp: Some("MockISP".into()),
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: None,
        last_latency_ms: None,
        hk_redirected: None,
        last_checked_at: None,
        last_error: None,
        notes: String::new(),
    };
    let listen_port = mgr.ensure_node_running(&node).await.unwrap();

    // 3a. 验证 HTTP CONNECT 走通
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", listen_port))
            .await
            .unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 64];
        let n = s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

        s.write_all(b"ping-http").await.unwrap();
        let mut back = [0u8; 16];
        let n2 = s.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"ping-http");
    }

    // 3b. 验证同一端口 SOCKS5 走通
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", listen_port))
            .await
            .unwrap();
        s.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut m = [0u8; 2];
        s.read_exact(&mut m).await.unwrap();
        assert_eq!(m, [0x05, 0x00]);

        let mut req = vec![0x05, 0x01, 0x00, 0x01, 127, 0, 0, 1];
        req.extend_from_slice(&echo_port.to_be_bytes());
        s.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        s.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep[1], 0x00);

        s.write_all(b"ping-socks5").await.unwrap();
        let mut back = [0u8; 16];
        let n2 = s.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"ping-socks5");
    }

    // 3c. 验证实时遥测采集到了连接数、字节流量和最近命中目标
    let snaps = mgr.status_snapshots().await;
    let mock_snap = snaps.iter().find(|s| s.proxy_id == "mock-1").unwrap();
    assert!(mock_snap.total_conns >= 2);
    assert!(mock_snap.bytes_tx > 0 && mock_snap.bytes_rx > 0);
    assert!(!mock_snap.recent_hosts.is_empty());

    // 4. 验证坏密码上游必然失败（绝不回退直连到 echo_port）
    let bad_node = ProxyNode {
        id: "mock-bad".into(),
        local_port: 0,
        upstream_url: format!("socks5://u1:wrong@127.0.0.1:{socks_port}"),
        ..node
    };
    let bad_port = mgr.ensure_node_running(&bad_node).await.unwrap();
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", bad_port))
            .await
            .unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 64];
        let n = s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("502 Bad Gateway"));
    }

    mgr.stop_all().await;
}

/// 验证 IDE 免 TUN 动态路由端口（默认 18921 机制）：
/// 1. 未绑定任何账号出口时 Fail-Closed 返回 HTTP 503 拒连；
/// 2. 绑定账号 A (出口 1) 后正常经出口 1 转发；
/// 3. 原子切换至账号 B (出口 2) 后，同一路由端口立即走出口 2 且代际递增；
/// 4. 清空路由或节点被标记送中时立即拒连，绝不回退直连。
#[tokio::test]
async fn ide_dynamic_router_switches_egress_and_fails_closed() {
    // 启动两个带不同回显前缀的目标服务来代表两个不同出口落地效果
    let spawn_tagged_socks = |tag: &'static [u8]| async move {
        let srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = srv.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut c, _)) = srv.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut hdr = [0u8; 2];
                    if c.read_exact(&mut hdr).await.is_err() {
                        return;
                    }
                    let mut methods = vec![0u8; hdr[1] as usize];
                    let _ = c.read_exact(&mut methods).await;
                    let _ = c.write_all(&[0x05, 0x00]).await;
                    let mut req = [0u8; 4];
                    if c.read_exact(&mut req).await.is_err() {
                        return;
                    }
                    match req[3] {
                        0x01 => {
                            let mut rest = [0u8; 6];
                            let _ = c.read_exact(&mut rest).await;
                        }
                        0x03 => {
                            let mut l = [0u8; 1];
                            let _ = c.read_exact(&mut l).await;
                            let mut rest = vec![0u8; l[0] as usize + 2];
                            let _ = c.read_exact(&mut rest).await;
                        }
                        _ => return,
                    }
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    let mut buf = [0u8; 32];
                    if let Ok(n) = c.read(&mut buf).await {
                        let mut out = tag.to_vec();
                        out.extend_from_slice(&buf[..n]);
                        let _ = c.write_all(&out).await;
                    }
                });
            }
        });
        port
    };

    let socks_a = spawn_tagged_socks(b"EXIT_A:").await;
    let socks_b = spawn_tagged_socks(b"EXIT_B:").await;

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();

    // 1. 尚未绑定账号时必须 Fail-Closed (HTTP 503)
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        s.write_all(b"CONNECT daily-cloudcode-pa.googleapis.com:443 HTTP/1.1\r\nHost: daily-cloudcode-pa.googleapis.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 128];
        let n = s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("503 Service Unavailable"));
    }

    let make_node = |id: &str, name: &str, socks_port: u16| ProxyNode {
        id: id.into(),
        name: name.into(),
        local_port: 0,
        upstream_url: format!("socks5://127.0.0.1:{socks_port}"),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "US".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: None,
        country_code: Some("US".into()),
        isp: None,
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: Some(format!("10.0.0.{socks_port}")),
        last_latency_ms: None,
        hk_redirected: Some(false),
        last_checked_at: None,
        last_error: None,
        notes: String::new(),
    };

    let node_a = make_node("pa", "node-a", socks_a);
    let node_b = make_node("pb", "node-b", socks_b);

    // 2. 切到账号 A -> 走 EXIT_A
    let gen1 = mgr
        .set_ide_route("acc_a", "a@gmail.com", node_a)
        .await
        .unwrap();
    assert_eq!(gen1, 1);
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        s.write_all(b"CONNECT daily-cloudcode-pa.googleapis.com:443 HTTP/1.1\r\nHost: daily-cloudcode-pa.googleapis.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 128];
        let n = s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        s.write_all(b"hello").await.unwrap();
        let mut back = [0u8; 32];
        let n2 = s.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"EXIT_A:hello");
    }

    // 3. 原子切到账号 B -> 同一 router_port 立即走 EXIT_B
    let gen2 = mgr
        .set_ide_route("acc_b", "b@gmail.com", node_b)
        .await
        .unwrap();
    assert_eq!(gen2, 2);
    {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        s.write_all(b"CONNECT play.googleapis.com:443 HTTP/1.1\r\nHost: play.googleapis.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 128];
        let n = s.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        s.write_all(b"world").await.unwrap();
        let mut back = [0u8; 32];
        let n2 = s.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"EXIT_B:world");
    }

    let snap = mgr.ide_router_snapshot(router_port).await;
    assert_eq!(snap.account_email.as_deref(), Some("b@gmail.com"));
    assert_eq!(snap.proxy_name.as_deref(), Some("node-b"));
    assert_eq!(snap.generation, 2);
    assert!(snap.recent_hosts.iter().any(|h| h.target == "play.googleapis.com:443" && h.ok));

    mgr.stop_all().await;
}

/// 验证 IDE 动态路由 (:18921) 的出站分流与无重启热切换：
/// 1. 分流模式（split + auto hop）：Google 域名走账号专属出口 (EXIT_ACCOUNT)，非 Google 域名走本地跳板 (EXIT_HOP)；
/// 2. 同一端口热切换为全局模式（global）：非 Google 域名立即改走账号专属出口 (EXIT_ACCOUNT)，无需重启监听；
/// 3. 最近命中记录准确标注 `route = "account"` / `"hop"`。
#[tokio::test]
async fn ide_router_split_vs_global_routing_e2e() {
    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    let spawn_tagged_socks = |tag: &'static [u8]| async move {
        let srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = srv.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut c, _)) = srv.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut hdr = [0u8; 2];
                    if c.read_exact(&mut hdr).await.is_err() {
                        return;
                    }
                    let mut methods = vec![0u8; hdr[1] as usize];
                    let _ = c.read_exact(&mut methods).await;
                    let _ = c.write_all(&[0x05, 0x00]).await;
                    let mut req = [0u8; 4];
                    if c.read_exact(&mut req).await.is_err() {
                        return;
                    }
                    match req[3] {
                        0x01 => {
                            let mut rest = [0u8; 6];
                            let _ = c.read_exact(&mut rest).await;
                        }
                        0x03 => {
                            let mut l = [0u8; 1];
                            let _ = c.read_exact(&mut l).await;
                            let mut rest = vec![0u8; l[0] as usize + 2];
                            let _ = c.read_exact(&mut rest).await;
                        }
                        _ => return,
                    }
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    let mut buf = [0u8; 32];
                    if let Ok(n) = c.read(&mut buf).await {
                        let mut out = tag.to_vec();
                        out.extend_from_slice(&buf[..n]);
                        let _ = c.write_all(&out).await;
                    }
                });
            }
        });
        port
    };

    let account_socks = spawn_tagged_socks(b"ACCOUNT:").await;
    let hop_socks = spawn_tagged_socks(b"HOP:").await;

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();

    let node = ProxyNode {
        id: "p-acc".into(),
        name: "us-res".into(),
        local_port: 0,
        upstream_url: format!("socks5://127.0.0.1:{account_socks}"),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "US".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: None,
        country_code: Some("US".into()),
        isp: None,
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: Some("203.0.113.5".into()),
        last_latency_ms: None,
        hk_redirected: Some(false),
        last_checked_at: None,
        last_error: None,
        notes: String::new(),
    };
    mgr.set_ide_route("a1", "a1@gmail.com", node).await.unwrap();

    // 1. 启用分流模式（Google -> ACCOUNT, 非 Google -> HOP）
    let mut s = AppSettings::default();
    s.ide_route_mode = "split".into();
    s.ide_split_fallback = "auto".into();
    s.default_local_hop = format!("127.0.0.1:{hop_socks}");
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;

    let connect_and_echo = |host: &'static str, msg: &'static [u8]| async move {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        let req = format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n");
        c.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        c.write_all(msg).await.unwrap();
        let mut back = [0u8; 64];
        let n2 = c.read(&mut back).await.unwrap();
        String::from_utf8_lossy(&back[..n2]).to_string()
    };

    assert_eq!(
        connect_and_echo("cloudcode-pa.googleapis.com", b"g1").await,
        "ACCOUNT:g1"
    );
    assert_eq!(
        connect_and_echo("github.com", b"dev1").await,
        "HOP:dev1"
    );

    let snap_split = mgr.ide_router_snapshot(router_port).await;
    assert_eq!(snap_split.route_mode, "split");
    assert_eq!(snap_split.split_account_conns, 1);
    assert_eq!(snap_split.split_bypass_conns, 1);
    assert!(
        snap_split
            .recent_hosts
            .iter()
            .any(|h| h.target == "cloudcode-pa.googleapis.com:443" && h.route == "account")
    );
    assert!(
        snap_split
            .recent_hosts
            .iter()
            .any(|h| h.target == "github.com:443" && h.route == "hop")
    );

    // 2. 热切换为全局模式：github.com 立即改走 ACCOUNT（无需重启）
    s.ide_route_mode = "global".into();
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;
    assert_eq!(
        connect_and_echo("github.com", b"dev2").await,
        "ACCOUNT:dev2"
    );

    mgr.stop_all().await;
}

async fn spawn_tagged_socks_mock(tag: &'static [u8]) -> u16 {
    let srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = srv.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut c, _)) = srv.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut hdr = [0u8; 2];
                if c.read_exact(&mut hdr).await.is_err() {
                    return;
                }
                let mut methods = vec![0u8; hdr[1] as usize];
                let _ = c.read_exact(&mut methods).await;
                let _ = c.write_all(&[0x05, 0x00]).await;
                let mut req = [0u8; 4];
                if c.read_exact(&mut req).await.is_err() {
                    return;
                }
                match req[3] {
                    0x01 => {
                        let mut rest = [0u8; 6];
                        let _ = c.read_exact(&mut rest).await;
                    }
                    0x03 => {
                        let mut l = [0u8; 1];
                        let _ = c.read_exact(&mut l).await;
                        let mut rest = vec![0u8; l[0] as usize + 2];
                        let _ = c.read_exact(&mut rest).await;
                    }
                    0x04 => {
                        let mut rest = [0u8; 18];
                        let _ = c.read_exact(&mut rest).await;
                    }
                    _ => return,
                }
                let _ = c
                    .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                    .await;
                let mut buf = [0u8; 256];
                if let Ok(n) = c.read(&mut buf).await {
                    let mut out = tag.to_vec();
                    out.extend_from_slice(&buf[..n]);
                    let _ = c.write_all(&out).await;
                }
            });
        }
    });
    port
}

fn make_test_node(id: &str, name: &str, socks_port: u16) -> ProxyNode {
    ProxyNode {
        id: id.into(),
        name: name.into(),
        local_port: 0,
        upstream_url: format!("socks5://127.0.0.1:{socks_port}"),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "US".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: None,
        country_code: Some("US".into()),
        isp: None,
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: Some("203.0.113.10".into()),
        last_latency_ms: None,
        hk_redirected: Some(false),
        last_checked_at: None,
        last_error: None,
        notes: String::new(),
    }
}

/// 严格安全测试：分流模式下即使跳板在线，只要账号出口未绑定或被禁用/送中，
/// 所有 Google 域名与未知公网 IP 必须 Fail-Closed 拒连（HTTP 503 / SOCKS5 0x02），绝不降级走跳板或直连；
/// 同时非 Google 开发域名仍正常走跳板。
#[tokio::test]
async fn ide_router_split_fail_closed_never_leaks_google_to_hop_or_direct() {
    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    let hop_socks = spawn_tagged_socks_mock(b"HOP:").await;
    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();

    let mut s = AppSettings::default();
    s.ide_route_mode = "split".into();
    s.ide_split_fallback = "auto".into();
    s.default_local_hop = format!("127.0.0.1:{hop_socks}");
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;

    // 1. 未绑定任何账号出口：Google (HTTP CONNECT) 必须返回 503
    for host in [
        "daily-cloudcode-pa.googleapis.com",
        "accounts.google.com",
        "antigravity.google",
        "142.250.190.78",
    ] {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        let req = format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n");
        c.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        let resp_str = String::from_utf8_lossy(&resp[..n]);
        assert!(
            resp_str.contains("503 Service Unavailable"),
            "Google/IP {host} MUST fail-closed with 503 when unbound, got: {resp_str}"
        );
    }

    // 2. 未绑定任何账号出口：Google (SOCKS5) 必须返回 0x02 拒连码
    {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        c.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut m = [0u8; 2];
        c.read_exact(&mut m).await.unwrap();
        assert_eq!(m, [0x05, 0x00]);
        let dom = b"oauth2.googleapis.com";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, dom.len() as u8];
        req.extend_from_slice(dom);
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        c.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep[1], 0x02, "SOCKS5 Google must fail-closed with 0x02");
    }

    // 3. 同一未绑状态下，非 Google 域名 github.com 仍正常经跳板放行
    {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        c.write_all(b"CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        c.write_all(b"git").await.unwrap();
        let mut back = [0u8; 32];
        let n2 = c.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"HOP:git");
    }

    // 4. 绑定节点后将其标记送中并刷新路由 -> Google 立即恢复 Fail-Closed 503
    let acc_socks = spawn_tagged_socks_mock(b"ACC:").await;
    let mut node = make_test_node("p-hk", "hk-node", acc_socks);
    mgr.set_ide_route("a1", "a1@gmail.com", node.clone())
        .await
        .unwrap();
    node.hk_redirected = Some(true);
    mgr.refresh_ide_route_from_nodes(&[node]).await;

    let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
        .await
        .unwrap();
    c.write_all(b"CONNECT accounts.google.com:443 HTTP/1.1\r\nHost: accounts.google.com:443\r\n\r\n")
        .await
        .unwrap();
    let mut resp = [0u8; 128];
    let n = c.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("503 Service Unavailable"));

    let snap = mgr.ide_router_snapshot(router_port).await;
    assert!(snap.recent_hosts.iter().any(|h| h.route == "blocked" && !h.ok));

    mgr.stop_all().await;
}

/// 端到端全协议分流测试（HTTP CONNECT + SOCKS5 域名 + 明文 HTTP GET）+ 私网/直连验证 + 切号出口留痕冻结。
#[tokio::test]
async fn ide_router_split_all_protocols_direct_and_frozen_egress_audit() {
    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    // 启动一个本地直连回显服务（验证 direct 路线不经过任何代理）
    let direct_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let direct_port = direct_srv.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = direct_srv.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf).await {
                    let mut out = b"DIRECT:".to_vec();
                    out.extend_from_slice(&buf[..n]);
                    let _ = s.write_all(&out).await;
                }
            });
        }
    });

    let acc_a_socks = spawn_tagged_socks_mock(b"ACC_A:").await;
    let acc_b_socks = spawn_tagged_socks_mock(b"ACC_B:").await;
    let hop_socks = spawn_tagged_socks_mock(b"HOP:").await;

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();
    mgr.set_ide_route("a1", "a1@gmail.com", make_test_node("pa", "node-a", acc_a_socks))
        .await
        .unwrap();

    let mut s = AppSettings::default();
    s.ide_route_mode = "split".into();
    s.ide_split_fallback = "auto".into();
    s.default_local_hop = format!("127.0.0.1:{hop_socks}");
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;

    // 1. SOCKS5 域名分流：Google -> ACC_A, crates.io -> HOP
    let socks5_domain = |dom: &'static str, msg: &'static [u8]| async move {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        c.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        let mut m = [0u8; 2];
        c.read_exact(&mut m).await.unwrap();
        let mut req = vec![0x05, 0x01, 0x00, 0x03, dom.len() as u8];
        req.extend_from_slice(dom.as_bytes());
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        c.read_exact(&mut rep).await.unwrap();
        assert_eq!(rep[1], 0x00);
        c.write_all(msg).await.unwrap();
        let mut back = [0u8; 64];
        let n = c.read(&mut back).await.unwrap();
        String::from_utf8_lossy(&back[..n]).to_string()
    };
    assert_eq!(socks5_domain("oauth2.googleapis.com", b"s1").await, "ACC_A:s1");
    assert_eq!(socks5_domain("crates.io", b"s2").await, "HOP:s2");

    // 2. 明文 HTTP 代理分流：dl.gvt1.com -> ACC_A, example.com -> HOP
    {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        c.write_all(b"GET http://dl.gvt1.com/ping HTTP/1.1\r\nHost: dl.gvt1.com\r\n\r\n")
            .await
            .unwrap();
        let mut back = [0u8; 128];
        let n = c.read(&mut back).await.unwrap();
        assert!(String::from_utf8_lossy(&back[..n]).starts_with("ACC_A:GET /ping"));
    }
    {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        c.write_all(b"GET http://example.com/ping HTTP/1.1\r\nHost: example.com\r\n\r\n")
            .await
            .unwrap();
        let mut back = [0u8; 128];
        let n = c.read(&mut back).await.unwrap();
        assert!(String::from_utf8_lossy(&back[..n]).starts_with("HOP:GET /ping"));
    }

    // 3. 私网/回环 127.0.0.1 在分流模式下走直连（不进 ACC_A 也不进 HOP）
    {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{direct_port} HTTP/1.1\r\nHost: 127.0.0.1:{direct_port}\r\n\r\n"
        );
        c.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        c.write_all(b"lan").await.unwrap();
        let mut back = [0u8; 64];
        let n2 = c.read(&mut back).await.unwrap();
        assert_eq!(&back[..n2], b"DIRECT:lan");
    }

    // 4. 切换账号到 node-b 后，新记录写 node-b，而历史记录仍冻结保留 node-a
    mgr.set_ide_route("a2", "a2@gmail.com", make_test_node("pb", "node-b", acc_b_socks))
        .await
        .unwrap();
    assert_eq!(socks5_domain("accounts.google.com", b"s3").await, "ACC_B:s3");

    let snap = mgr.ide_router_snapshot(router_port).await;
    assert!(
        snap.recent_hosts
            .iter()
            .any(|h| h.target == "oauth2.googleapis.com:443"
                && h.route == "account"
                && h.egress == "node-a"),
        "historical entry must keep frozen egress node-a"
    );
    assert!(
        snap.recent_hosts
            .iter()
            .any(|h| h.target == "accounts.google.com:443"
                && h.route == "account"
                && h.egress == "node-b")
    );
    assert!(
        snap.recent_hosts
            .iter()
            .any(|h| h.target == "crates.io:443"
                && h.route == "hop"
                && h.egress == format!("127.0.0.1:{hop_socks}"))
    );
    assert!(
        snap.recent_hosts
            .iter()
            .any(|h| h.target == format!("127.0.0.1:{direct_port}") && h.route == "direct")
    );

    mgr.stop_all().await;
}

/// 严格隔离边界测试：即使 IDE 路由开启了分流模式，单号专属桥接 (:109XX，供 Camoufox 隔离浏览器使用)
/// 必须始终 100% 全量走该账号专属出口，绝不做任何分流（防止浏览器人机验证/IP检测串 IP）。
#[tokio::test]
async fn single_account_bridge_never_splits_even_when_ide_is_in_split_mode() {
    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    let acc_socks = spawn_tagged_socks_mock(b"CAMOUFOX_ACC:").await;
    let hop_socks = spawn_tagged_socks_mock(b"HOP:").await;

    let mgr = BridgeManager::new();
    let mut s = AppSettings::default();
    s.ide_route_mode = "split".into();
    s.ide_split_fallback = "auto".into();
    s.default_local_hop = format!("127.0.0.1:{hop_socks}");
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;

    let node = make_test_node("p-cfx", "cfx-us", acc_socks);
    let single_port = mgr.ensure_node_running(&node).await.unwrap();

    for host in ["cloudcode-pa.googleapis.com", "github.com", "api.ipify.org"] {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", single_port))
            .await
            .unwrap();
        let req = format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n");
        c.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));
        c.write_all(b"chk").await.unwrap();
        let mut back = [0u8; 64];
        let n2 = c.read(&mut back).await.unwrap();
        assert_eq!(
            String::from_utf8_lossy(&back[..n2]),
            "CAMOUFOX_ACC:chk",
            "single-account bridge must NEVER split {host}"
        );
    }

    mgr.stop_all().await;
}

/// 三栏常驻分流真实 TCP 端到端测试：
/// 1. 默认兜底 = 前置代理时：常规未命中域 -> HOP，自定义账号域 -> ACC，自定义直连域 -> Direct（绝不发往 HOP/ACC）；
/// 2. 热切换默认兜底 = 本机直连时：自定义前置域 -> HOP，Google 核心域 -> ACC。
#[tokio::test]
async fn ide_split_router_three_way_direct_and_hop_overrides_live_tcp() {
    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    let acc_socks = spawn_tagged_socks_mock(b"ACC:").await;
    let hop_socks = spawn_tagged_socks_mock(b"HOP:").await;

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();
    mgr.set_ide_route("a1", "a1@gmail.com", make_test_node("pa", "node-a", acc_socks))
        .await
        .unwrap();

    let mut s = AppSettings::default();
    s.ide_route_mode = "split".into();
    s.ide_split_fallback = "auto".into();
    s.default_local_hop = format!("127.0.0.1:{hop_socks}");
    s.ide_split_extra_account_domains = "claude.ai".into();
    s.ide_split_direct_domains = "cn-direct.invalid".into();
    s.ide_split_hop_domains = "crates.io".into();
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;

    let connect_send = |host: &'static str, msg: &'static [u8]| async move {
        let mut c = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
            .await
            .unwrap();
        let req = format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n");
        c.write_all(req.as_bytes()).await.unwrap();
        let mut resp = [0u8; 128];
        let n = c.read(&mut resp).await.unwrap();
        let hdr = String::from_utf8_lossy(&resp[..n]).to_string();
        if !hdr.contains("200 Connection Established") {
            return hdr;
        }
        c.write_all(msg).await.unwrap();
        let mut back = [0u8; 64];
        let n2 = c.read(&mut back).await.unwrap();
        String::from_utf8_lossy(&back[..n2]).to_string()
    };

    // 默认走前置：github.com -> HOP，claude.ai -> ACC，googleapis.com -> ACC
    assert_eq!(connect_send("github.com", b"m1").await, "HOP:m1");
    assert_eq!(connect_send("api.claude.ai", b"m2").await, "ACC:m2");
    assert_eq!(
        connect_send("cloudcode-pa.googleapis.com", b"m3").await,
        "ACC:m3"
    );

    // 自定义直连域 cn-direct.invalid 必须走本机直连（既不发往 HOP 也不发往 ACC，因 .invalid 无 DNS 而 502，日志记为 direct）
    let direct_resp = connect_send("cn-direct.invalid", b"m4").await;
    assert!(
        direct_resp.contains("502 Bad Gateway"),
        "custom direct domain must NOT hit mock HOP/ACC, got: {direct_resp}"
    );
    let snap1 = mgr.ide_router_snapshot(router_port).await;
    assert!(
        snap1
            .recent_hosts
            .iter()
            .any(|h| h.target == "cn-direct.invalid:443" && h.route == "direct"),
        "expected cn-direct.invalid logged with route=direct"
    );

    // 热切默认兜底为「本机直连」：命中自定义前置栏的 crates.io 仍单独走 HOP！
    s.ide_split_fallback = "direct".into();
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
        .await;
    assert_eq!(connect_send("crates.io", b"m5").await, "HOP:m5");
    assert_eq!(
        connect_send("accounts.google.com", b"m6").await,
        "ACC:m6"
    );

    mgr.stop_all().await;
}

/// 端到端预检门禁测试：验证经动态路由端口 (:18921 机制) 执行 Google API 预检时，
/// 对已关闭上游与 TLS 挂死黑洞上游稳定 Fail-Closed 拦截，对返回 HTTP 401 的可达上游判定健康。
#[tokio::test]
async fn ide_router_preflight_blocks_dead_or_blackhole_and_allows_reachable_upstream() {
    use agy_route::bridge::probe::{preflight_google_api_via_port, preflight_url_via_port};
    use std::time::Duration;

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();

    // 1. 绑定一个未监听的坏上游端口 -> 预检必须快速拦截
    let dead_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead_srv.local_addr().unwrap().port();
    drop(dead_srv);
    mgr.set_ide_route(
        "a-dead",
        "dead@gmail.com",
        make_test_node("p-dead", "dead-us", dead_port),
    )
    .await
    .unwrap();
    let dead_res = preflight_google_api_via_port(router_port, 2).await;
    assert!(dead_res.is_err(), "dead upstream must be blocked by preflight");

    // 1.1 验证 preflight_proxy_node_google_api 在节点端口未监听时，报错明确点名节点名称与端口号
    let mut named_dead = make_test_node("p-named-dead", "账号01-美国", dead_port);
    named_dead.local_port = dead_port;
    let named_err = agy_route::bridge::probe::preflight_proxy_node_google_api(&named_dead, 2)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        named_err.contains("账号01-美国") && named_err.contains(&format!(":{dead_port}")),
        "preflight error should mention node name and port, got: {named_err}"
    );

    // 2. 绑定一个模拟上游：完成 SOCKS5 握手但永不返回 TLS 响应（模拟 FlClash 故障节点 TLS 挂死）
    let blackhole_socks = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let blackhole_port = blackhole_socks.local_addr().unwrap().port();
    let bh_task = tokio::spawn(async move {
        if let Ok((mut c, _)) = blackhole_socks.accept().await {
            let mut hdr = [0u8; 2];
            if c.read_exact(&mut hdr).await.is_ok() {
                let mut m = vec![0u8; hdr[1] as usize];
                let _ = c.read_exact(&mut m).await;
                let _ = c.write_all(&[0x05, 0x00]).await;
                let mut req = [0u8; 4];
                if c.read_exact(&mut req).await.is_ok() {
                    if req[3] == 0x03 {
                        let mut l = [0u8; 1];
                        let _ = c.read_exact(&mut l).await;
                        let mut d = vec![0u8; l[0] as usize];
                        let _ = c.read_exact(&mut d).await;
                    } else if req[3] == 0x01 {
                        let mut ip = [0u8; 4];
                        let _ = c.read_exact(&mut ip).await;
                    }
                    let mut p = [0u8; 2];
                    let _ = c.read_exact(&mut p).await;
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    // 建好隧道后挂起不回复任何 TLS ServerHello
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
            }
        }
    });
    mgr.set_ide_route(
        "a-bh",
        "bh@gmail.com",
        make_test_node("p-bh", "blackhole-us", blackhole_port),
    )
    .await
    .unwrap();
    let start = std::time::Instant::now();
    let bh_res = preflight_google_api_via_port(router_port, 1).await;
    bh_task.abort();
    assert!(bh_res.is_err(), "blackhole TLS hang must be blocked by preflight");
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "blackhole preflight must time out within bounded window"
    );

    // 3. 绑定一个可达上游：对 Google API 路径返回 HTTP 401 -> 预检必须放行
    let ok_socks = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ok_port = ok_socks.local_addr().unwrap().port();
    let ok_task = tokio::spawn(async move {
        if let Ok((mut c, _)) = ok_socks.accept().await {
            let mut hdr = [0u8; 2];
            if c.read_exact(&mut hdr).await.is_ok() {
                let mut m = vec![0u8; hdr[1] as usize];
                let _ = c.read_exact(&mut m).await;
                let _ = c.write_all(&[0x05, 0x00]).await;
                let mut req = [0u8; 4];
                if c.read_exact(&mut req).await.is_ok() {
                    if req[3] == 0x03 {
                        let mut l = [0u8; 1];
                        let _ = c.read_exact(&mut l).await;
                        let mut d = vec![0u8; l[0] as usize];
                        let _ = c.read_exact(&mut d).await;
                    } else if req[3] == 0x01 {
                        let mut ip = [0u8; 4];
                        let _ = c.read_exact(&mut ip).await;
                    }
                    let mut p = [0u8; 2];
                    let _ = c.read_exact(&mut p).await;
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    let mut http_req = [0u8; 1024];
                    let _ = c.read(&mut http_req).await;
                    let _ = c
                        .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                }
            }
        }
    });
    mgr.set_ide_route(
        "a-ok",
        "ok@gmail.com",
        make_test_node("p-ok", "healthy-us", ok_port),
    )
    .await
    .unwrap();
    let ok_res = preflight_url_via_port(
        router_port,
        "http://daily-cloudcode-pa.googleapis.com/v1internal:loadCodeAssist",
        3,
    )
    .await;
    let ok_abort = ok_task.abort_handle();
    if tokio::time::timeout(std::time::Duration::from_millis(500), ok_task)
        .await
        .is_err()
    {
        ok_abort.abort();
    }
    assert!(
        ok_res.is_ok(),
        "reachable upstream returning 401 must pass preflight, got: {ok_res:?}"
    );

    mgr.stop_all().await;
}

/// 验证预检状态落库：失败写入 last_error 且保留历史出口 IP/送中标记，恢复通过后自动清除 last_error。
#[test]
fn store_preflight_status_preserves_egress_ip_and_clears_error_on_recovery() {
    use agy_route::core::storage::Store;

    let tmp_dir = std::env::temp_dir().join(format!(
        "agy-route-preflight-store-{}",
        uuid::Uuid::new_v4()
    ));
    let store = Store::open_in(&tmp_dir).unwrap();
    let mut node = make_test_node("p-store", "账号01-美国", 10801);
    node.local_port = 10901;
    node.last_egress_ip = Some("198.51.100.7".into());
    node.hk_redirected = Some(false);
    store.upsert_proxy(&node).unwrap();

    store
        .update_proxy_preflight_status("p-store", None, Some("Google API 预检失败: timeout"), 1770000200)
        .unwrap();
    let after_err = store.get_proxy("p-store").unwrap().unwrap();
    assert_eq!(after_err.last_error.as_deref(), Some("Google API 预检失败: timeout"));
    assert_eq!(after_err.last_latency_ms, None);
    assert_eq!(after_err.last_checked_at, Some(1770000200));
    assert_eq!(after_err.last_egress_ip.as_deref(), Some("198.51.100.7"));
    assert_eq!(after_err.hk_redirected, Some(false));

    store
        .update_proxy_preflight_status("p-store", Some(312), None, 1770000300)
        .unwrap();
    let after_ok = store.get_proxy("p-store").unwrap().unwrap();
    assert_eq!(after_ok.last_error, None);
    assert_eq!(after_ok.last_latency_ms, Some(312));
    assert_eq!(after_ok.last_checked_at, Some(1770000300));
    assert_eq!(after_ok.last_egress_ip.as_deref(), Some("198.51.100.7"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// 验收 BUG-P1-08：在 split 模式下建立的 direct / hop 长连接，热切换策略至 global 时必须在 <200ms 内被主动断流。
#[tokio::test]
async fn ide_router_split_to_global_closes_existing_direct_and_hop_conns() {
    use std::time::{Duration, Instant};

    use agy_route::bridge::split::IdeSplitPolicy;
    use agy_route::core::models::AppSettings;

    // 1. 本地持久回显服务端（模拟 direct 目标长连接）
    let echo_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_port = echo_srv.local_addr().unwrap().port();
    let echo_task = tokio::spawn(async move {
        if let Ok((mut s, _)) = echo_srv.accept().await {
            let mut buf = [0u8; 64];
            while let Ok(n) = s.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                if s.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
        }
    });

    // 2. 本地持久 SOCKS5 跳板服务端（模拟 hop 长连接，建连后持续保持开启）
    let hop_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hop_port = hop_srv.local_addr().unwrap().port();
    let hop_task = tokio::spawn(async move {
        if let Ok((mut c, _)) = hop_srv.accept().await {
            let mut hdr = [0u8; 2];
            if c.read_exact(&mut hdr).await.is_ok() {
                let mut m = vec![0u8; hdr[1] as usize];
                let _ = c.read_exact(&mut m).await;
                let _ = c.write_all(&[0x05, 0x00]).await;
                let mut req = [0u8; 4];
                if c.read_exact(&mut req).await.is_ok() {
                    if req[3] == 0x03 {
                        let mut l = [0u8; 1];
                        let _ = c.read_exact(&mut l).await;
                        let mut rest = vec![0u8; l[0] as usize + 2];
                        let _ = c.read_exact(&mut rest).await;
                    }
                    let _ = c
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    let mut buf = [0u8; 64];
                    while let Ok(n) = c.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        if c.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    });

    let mgr = BridgeManager::new();
    let router_port = mgr.ensure_ide_router_running(0).await.unwrap();

    let mut split_settings = AppSettings::default();
    split_settings.ide_route_mode = "split".into();
    split_settings.ide_split_fallback = "hop".into();
    split_settings.default_local_hop = format!("socks5://127.0.0.1:{hop_port}");
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&split_settings))
        .await;

    // 绑定一个有效账号节点（即使后续保持同账号，仅切分流策略也应瞬断所有存量连接）
    let mut node = make_test_node("p-acc", "acc-us", 10899);
    node.local_port = 0;
    mgr.set_ide_route("acc-1", "u@example.com", node)
        .await
        .unwrap();

    // 建立 direct 长连接（127.0.0.1:<echo_port> 命中内置本地直连）
    let mut direct_conn = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
        .await
        .unwrap();
    let req_direct = format!(
        "CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n"
    );
    direct_conn.write_all(req_direct.as_bytes()).await.unwrap();
    let mut hdr_buf = [0u8; 128];
    let n = direct_conn.read(&mut hdr_buf).await.unwrap();
    assert!(String::from_utf8_lossy(&hdr_buf[..n]).contains("200 Connection Established"));
    direct_conn.write_all(b"ping-direct").await.unwrap();
    let mut echo_buf = [0u8; 32];
    let n2 = direct_conn.read(&mut echo_buf).await.unwrap();
    assert_eq!(&echo_buf[..n2], b"ping-direct");

    // 建立 hop 长连接（github.com:443 在 split+hop 模式下走前置跳板）
    let mut hop_conn = tokio::net::TcpStream::connect(("127.0.0.1", router_port))
        .await
        .unwrap();
    hop_conn
        .write_all(b"CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n")
        .await
        .unwrap();
    let n = hop_conn.read(&mut hdr_buf).await.unwrap();
    assert!(String::from_utf8_lossy(&hdr_buf[..n]).contains("200 Connection Established"));
    hop_conn.write_all(b"ping-hop").await.unwrap();
    let n3 = hop_conn.read(&mut echo_buf).await.unwrap();
    assert_eq!(&echo_buf[..n3], b"ping-hop");

    // 热切换策略：split -> global
    let mut global_settings = split_settings.clone();
    global_settings.ide_route_mode = "global".into();
    let switched_at = Instant::now();
    mgr.set_ide_split_policy(IdeSplitPolicy::from_settings(&global_settings))
        .await;

    // 断言 direct 与 hop 两条旧长连接均在 <200ms 内被服务端主动关闭
    let mut drain_d = [0u8; 16];
    let d_res = tokio::time::timeout(Duration::from_millis(200), direct_conn.read(&mut drain_d))
        .await
        .expect("direct keep-alive connection must close within 200ms after split->global switch");
    assert!(
        matches!(d_res, Ok(0) | Err(_)),
        "expected EOF/closed on direct conn, got {d_res:?}"
    );

    let mut drain_h = [0u8; 16];
    let h_res = tokio::time::timeout(Duration::from_millis(200), hop_conn.read(&mut drain_h))
        .await
        .expect("hop keep-alive connection must close within 200ms after split->global switch");
    assert!(
        matches!(h_res, Ok(0) | Err(_)),
        "expected EOF/closed on hop conn, got {h_res:?}"
    );
    assert!(
        switched_at.elapsed() < Duration::from_millis(200),
        "disconnect latency exceeded 200ms"
    );

    echo_task.abort();
    hop_task.abort();
    mgr.stop_all().await;
}

/// 可选本机真端口只读冒烟测试（默认 ignored，不干扰离线/CI `cargo test`）。
#[tokio::test]
#[ignore = "requires live local proxy ports 10901/10902/18921"]
async fn live_local_ports_preflight_smoke() {
    use agy_route::bridge::probe::{DEFAULT_PREFLIGHT_TIMEOUT_SECS, preflight_google_api_via_port};

    for port in [10901u16, 10902, 18921] {
        let res = preflight_google_api_via_port(port, DEFAULT_PREFLIGHT_TIMEOUT_SECS).await;
        println!("[live-preflight] 127.0.0.1:{port} => {res:?}");
    }
}
