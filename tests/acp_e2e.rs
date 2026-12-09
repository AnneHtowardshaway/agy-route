//! 2ACP 多会话多账号聚合路由器端到端测试（纯内存双工通道 + Mock ACP 后端，不触碰网络或真实 Keyring）。

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agy_route::core::acp_router::{
    AcpBackendFactory, AcpRouterOptions, SpawnedAcpBackend, run_acp_router_io,
};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Default)]
struct MockState {
    spawn_counts: HashMap<String, usize>,
    init_counts: HashMap<String, usize>,
    rate_limit_accounts: HashSet<String>,
    reverse_req_replies: Vec<(String, Value)>,
    received_modes: Vec<(String, String)>,
    received_configs: Vec<(String, String, String)>,
    received_prompts: Vec<(String, Value)>,
    fail_on_turn: HashMap<String, usize>,
    quota_floor_breach: HashMap<String, (i32, i32)>,
}

struct MockAcpFactory {
    accounts: Vec<String>,
    state: Arc<Mutex<MockState>>,
    trigger_reverse_on_prompt: bool,
}

impl AcpBackendFactory for MockAcpFactory {
    fn select_account<'a>(
        &'a self,
        selector: &'a str,
        strategy: &'a str,
        busy_account_ids: &'a HashSet<String>,
        cooldown_account_ids: &'a HashSet<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>> {
        Box::pin(async move {
            if selector != "auto" && !selector.is_empty() {
                if self.accounts.iter().any(|a| a == selector) {
                    return Ok(selector.to_string());
                }
                bail!("account not found: {selector}");
            }
            let candidates: Vec<&String> = self
                .accounts
                .iter()
                .filter(|a| !cooldown_account_ids.contains(*a))
                .collect();
            if candidates.is_empty() {
                bail!("no available mock accounts");
            }
            if strategy == "spread" {
                if let Some(idle) = candidates.iter().find(|a| !busy_account_ids.contains(**a)) {
                    return Ok((*idle).clone());
                }
            }
            Ok(candidates[0].clone())
        })
    }

    fn spawn_backend<'a>(
        &'a self,
        account_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<SpawnedAcpBackend>> + Send + 'a>> {
        let acc = account_id.to_string();
        let state = self.state.clone();
        let trigger_reverse = self.trigger_reverse_on_prompt;
        Box::pin(async move {
            {
                let mut st = state.lock().unwrap();
                *st.spawn_counts.entry(acc.clone()).or_insert(0) += 1;
            }
            let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<String>();
            let (stdout_tx, stdout_rx) = mpsc::unbounded_channel::<String>();

            let acc_task = acc.clone();
            let state_task = state.clone();
            tokio::spawn(async move {
                let mut seq: u64 = 0;
                while let Some(line) = stdin_rx.recv().await {
                    let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    let method = msg.get("method").and_then(|m| m.as_str());
                    let id = msg.get("id").cloned();

                    // 客户端回复了后端的反向请求
                    if method.is_none() {
                        state_task
                            .lock()
                            .unwrap()
                            .reverse_req_replies
                            .push((acc_task.clone(), msg));
                        continue;
                    }

                    match method.unwrap() {
                        "initialize" => {
                            *state_task
                                .lock()
                                .unwrap()
                                .init_counts
                                .entry(acc_task.clone())
                                .or_insert(0) += 1;
                            let resp = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "protocolVersion": 1,
                                    "agentInfo": {"name": "Mock ACP", "version": "1.5.25", "account": acc_task}
                                }
                            });
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/new" => {
                            seq += 1;
                            let sid = format!("sid-{acc_task}-{seq}");
                            let resp = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "sessionId": sid,
                                    "models": {"availableModels": [{"modelId": "gemini-4-neon-high"}]}
                                }
                            });
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/load" => {
                            let sid = msg["params"]["sessionId"].as_str().unwrap_or("");
                            let resp = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {"loaded": true, "sessionId": sid, "account": acc_task}
                            });
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/set_mode" => {
                            let mode_id = msg["params"]["modeId"].as_str().unwrap_or("").to_string();
                            state_task
                                .lock()
                                .unwrap()
                                .received_modes
                                .push((acc_task.clone(), mode_id));
                            let resp = json!({"jsonrpc": "2.0", "id": id, "result": {}});
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/set_config_option" => {
                            let k = msg["params"]["configId"].as_str().unwrap_or("").to_string();
                            let v = msg["params"]["value"].as_str().unwrap_or("").to_string();
                            state_task
                                .lock()
                                .unwrap()
                                .received_configs
                                .push((acc_task.clone(), k, v));
                            let resp = json!({"jsonrpc": "2.0", "id": id, "result": {}});
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/prompt" => {
                            let (should_429, prompt_sid) = {
                                let mut st = state_task.lock().unwrap();
                                st.received_prompts
                                    .push((acc_task.clone(), msg["params"].clone()));
                                let turn_idx = st
                                    .received_prompts
                                    .iter()
                                    .filter(|(a, _)| a == &acc_task)
                                    .count();
                                let hit_turn = st
                                    .fail_on_turn
                                    .get(&acc_task)
                                    .is_some_and(|&t| turn_idx >= t);
                                (
                                    st.rate_limit_accounts.contains(&acc_task) || hit_turn,
                                    msg["params"]["sessionId"].as_str().unwrap_or("").to_string(),
                                )
                            };
                            if should_429 {
                                let resp = json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "error": {"code": -32603, "message": "HTTP 429 RESOURCE_EXHAUSTED quota exceeded"}
                                });
                                let _ = stdout_tx.send(resp.to_string());
                                continue;
                            }
                            if trigger_reverse {
                                // 故意两个后端都用同一个反向请求 id = 42 测试防碰撞重写！
                                let rev = json!({
                                    "jsonrpc": "2.0",
                                    "id": 42,
                                    "method": "session/request_permission",
                                    "params": {"sessionId": prompt_sid, "account": acc_task}
                                });
                                let _ = stdout_tx.send(rev.to_string());
                            }
                            let notif = json!({
                                "jsonrpc": "2.0",
                                "method": "session/update",
                                "params": {
                                    "sessionId": prompt_sid,
                                    "account": acc_task,
                                    "update": {
                                        "sessionUpdate": "agent_message_chunk",
                                        "content": {"type": "text", "text": format!("reply from {acc_task}")}
                                    }
                                }
                            });
                            let _ = stdout_tx.send(notif.to_string());
                            let resp = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {"stopReason": "end_turn", "handledBy": acc_task}
                            });
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        "session/close" => {
                            let resp = json!({"jsonrpc": "2.0", "id": id, "result": {}});
                            let _ = stdout_tx.send(resp.to_string());
                        }
                        _ => {
                            let resp = json!({"jsonrpc": "2.0", "id": id, "result": {"ok": true}});
                            let _ = stdout_tx.send(resp.to_string());
                        }
                    }
                }
            });

            Ok(SpawnedAcpBackend {
                account_id: acc.clone(),
                account_email: format!("{acc}@example.com"),
                account_alias: acc,
                proxy_name: "mock-proxy".to_string(),
                proxy_port: 10999,
                token_file_path: None,
                stdin_tx,
                stdout_rx,
                _guard: None,
                _child: None,
            })
        })
    }

    fn check_quota_floor_breached<'a>(
        &'a self,
        account_id: &'a str,
        _model_hint: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = Option<(i32, i32)>> + Send + 'a>> {
        let res = self
            .state
            .lock()
            .unwrap()
            .quota_floor_breach
            .get(account_id)
            .copied();
        Box::pin(async move { res })
    }

    fn on_backend_shutdown(&self, _account_id: &str, _token_file_path: Option<&Path>) {}
}

async fn send_json(w: &mut tokio::io::DuplexStream, v: &Value) {
    w.write_all(format!("{}\n", v).as_bytes()).await.unwrap();
    w.flush().await.unwrap();
}

async fn recv_json(lines: &mut tokio::io::Lines<BufReader<tokio::io::DuplexStream>>) -> Value {
    let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
        .await
        .expect("timed out waiting for router output")
        .unwrap()
        .expect("unexpected EOF");
    serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn single_connection_multiplexes_two_sessions_across_two_accounts_with_init_replay() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_1_{}", Uuid::new_v4()));
    let state = Arc::new(Mutex::new(MockState::default()));
    let factory = Arc::new(MockAcpFactory {
        accounts: vec!["acc_a".into(), "acc_b".into()],
        state: state.clone(),
        trigger_reverse_on_prompt: false,
    });

    let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
    let (router_w, client_r) = tokio::io::duplex(64 * 1024);
    let opts = AcpRouterOptions {
        account_selector: "auto".into(),
        strategy: "spread".into(),
        auto_failover: true,
        dangerously_skip_permissions: false,
        extra_agy_args: vec![],
        order_override: vec![],
        quota_floor_override: None,
    };
    let task = tokio::spawn(run_acp_router_io(
        router_r,
        router_w,
        factory,
        tmp.clone(),
        opts,
    ));

    let mut lines = BufReader::new(client_r).lines();

    // 1. initialize
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientInfo":{"name":"test","version":"1"}}}),
    )
    .await;
    let init_r = recv_json(&mut lines).await;
    assert_eq!(init_r["id"], 1);
    assert_eq!(init_r["result"]["protocolVersion"], 1);

    // 2. 第 1 次 session/new -> acc_a
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":".","mcpServers":[]}}),
    )
    .await;
    let s1 = recv_json(&mut lines).await;
    let sid1 = s1["result"]["sessionId"].as_str().unwrap().to_string();
    assert!(sid1.starts_with("sid-acc_a-"));

    // 3. 第 2 次 session/new -> 自动避开忙碌的 acc_a，拉起 acc_b 并内部重放 initialize！
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":3,"method":"session/new","params":{"cwd":".","mcpServers":[]}}),
    )
    .await;
    let s2 = recv_json(&mut lines).await;
    let sid2 = s2["result"]["sessionId"].as_str().unwrap().to_string();
    assert!(sid2.starts_with("sid-acc_b-"));

    // 4. 分别给 sid1 和 sid2 发 prompt，验证粘性路由
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":4,"method":"session/prompt","params":{"sessionId":sid1,"prompt":[{"type":"text","text":"hi"}]}}),
    )
    .await;
    let n1 = recv_json(&mut lines).await;
    assert_eq!(n1["method"], "session/update");
    assert_eq!(n1["params"]["account"], "acc_a");
    let p1 = recv_json(&mut lines).await;
    assert_eq!(p1["id"], 4);
    assert_eq!(p1["result"]["handledBy"], "acc_a");

    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":5,"method":"session/prompt","params":{"sessionId":sid2,"prompt":[{"type":"text","text":"hi"}]}}),
    )
    .await;
    let n2 = recv_json(&mut lines).await;
    assert_eq!(n2["params"]["account"], "acc_b");
    let p2 = recv_json(&mut lines).await;
    assert_eq!(p2["id"], 5);
    assert_eq!(p2["result"]["handledBy"], "acc_b");

    drop(client_w);
    task.await.unwrap().unwrap();

    let st = state.lock().unwrap();
    assert_eq!(st.init_counts.get("acc_a"), Some(&1));
    assert_eq!(st.init_counts.get("acc_b"), Some(&1));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn reverse_requests_rewrite_and_restore_ids_without_collision() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_2_{}", Uuid::new_v4()));
    let state = Arc::new(Mutex::new(MockState::default()));
    let factory = Arc::new(MockAcpFactory {
        accounts: vec!["acc_a".into(), "acc_b".into()],
        state: state.clone(),
        trigger_reverse_on_prompt: true,
    });

    let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
    let (router_w, client_r) = tokio::io::duplex(64 * 1024);
    let opts = AcpRouterOptions {
        account_selector: "auto".into(),
        strategy: "spread".into(),
        auto_failover: true,
        dangerously_skip_permissions: false,
        extra_agy_args: vec![],
        order_override: vec![],
        quota_floor_override: None,
    };
    let task = tokio::spawn(run_acp_router_io(
        router_r,
        router_w,
        factory,
        tmp.clone(),
        opts,
    ));
    let mut lines = BufReader::new(client_r).lines();

    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
    let _ = recv_json(&mut lines).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"."}})).await;
    let sid1 = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":3,"method":"session/new","params":{"cwd":"."}})).await;
    let sid2 = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();

    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":10,"method":"session/prompt","params":{"sessionId":sid1}})).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":11,"method":"session/prompt","params":{"sessionId":sid2}})).await;

    // 收集 2 个反向请求（来自 acc_a 和 acc_b，原始 id 均为 42），验证重写后 ID 不冲突
    let mut reverse_reqs = Vec::new();
    let mut prompt_done = 0;
    while prompt_done < 2 {
        let m = recv_json(&mut lines).await;
        if m.get("method").and_then(|v| v.as_str()) == Some("session/request_permission") {
            reverse_reqs.push(m);
        } else if m.get("id") == Some(&json!(10)) || m.get("id") == Some(&json!(11)) {
            prompt_done += 1;
        }
    }
    assert_eq!(reverse_reqs.len(), 2);
    let rev_id_0 = reverse_reqs[0]["id"].as_u64().unwrap();
    let rev_id_1 = reverse_reqs[1]["id"].as_u64().unwrap();
    assert_ne!(rev_id_0, rev_id_1);

    // 乱序回复两个反向请求
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":rev_id_1,"result":{"outcome":"second"}})).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":rev_id_0,"result":{"outcome":"first"}})).await;

    tokio::time::sleep(Duration::from_millis(80)).await;
    drop(client_w);
    task.await.unwrap().unwrap();

    let replies = &state.lock().unwrap().reverse_req_replies;
    assert_eq!(replies.len(), 2);
    // 两个后端拿回的都是各自的原始 id = 42！
    assert!(replies.iter().all(|(_, m)| m["id"] == 42));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn rate_limit_429_triggers_cooldown_and_routes_next_session_to_healthy_account() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_3_{}", Uuid::new_v4()));
    let state = Arc::new(Mutex::new(MockState::default()));
    state.lock().unwrap().rate_limit_accounts.insert("acc_a".into());
    let factory = Arc::new(MockAcpFactory {
        accounts: vec!["acc_a".into(), "acc_b".into()],
        state: state.clone(),
        trigger_reverse_on_prompt: false,
    });

    let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
    let (router_w, client_r) = tokio::io::duplex(64 * 1024);
    let opts = AcpRouterOptions {
        account_selector: "auto".into(),
        strategy: "sequential".into(),
        auto_failover: false, // 测试显式关闭自动接力时的冷却提示与下次新建切号行为
        dangerously_skip_permissions: false,
        extra_agy_args: vec![],
        order_override: vec![],
        quota_floor_override: None,
    };
    let task = tokio::spawn(run_acp_router_io(
        router_r,
        router_w,
        factory,
        tmp.clone(),
        opts,
    ));
    let mut lines = BufReader::new(client_r).lines();

    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
    let _ = recv_json(&mut lines).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"."}})).await;
    let sid1 = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();
    assert!(sid1.starts_with("sid-acc_a-"));

    // 触发 429
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":sid1}})).await;
    let err_resp = recv_json(&mut lines).await;
    assert!(err_resp["error"]["message"].as_str().unwrap().contains("已标记 10 分钟冷却"));

    // 关闭旧会话后新建会话 -> 自动跳过冷却中的 acc_a，分配给 acc_b
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":4,"method":"session/close","params":{"sessionId":sid1}})).await;
    let _ = recv_json(&mut lines).await;

    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":5,"method":"session/new","params":{"cwd":"."}})).await;
    let s2 = recv_json(&mut lines).await;
    assert!(s2["result"]["sessionId"].as_str().unwrap().starts_with("sid-acc_b-"));

    drop(client_w);
    task.await.unwrap().unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn session_load_restores_original_account_from_persisted_session_map() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_4_{}", Uuid::new_v4()));

    // 第 1 轮：创建会话落在 acc_b（指定 --account acc_b）并关闭路由器
    let sid_saved = {
        let state = Arc::new(Mutex::new(MockState::default()));
        let factory = Arc::new(MockAcpFactory {
            accounts: vec!["acc_a".into(), "acc_b".into()],
            state,
            trigger_reverse_on_prompt: false,
        });
        let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
        let (router_w, client_r) = tokio::io::duplex(64 * 1024);
        let opts = AcpRouterOptions {
            account_selector: "acc_b".into(),
            strategy: "sequential".into(),
            auto_failover: true,
            dangerously_skip_permissions: false,
            extra_agy_args: vec![],
            order_override: vec![],
            quota_floor_override: None,
        };
        let task = tokio::spawn(run_acp_router_io(
            router_r,
            router_w,
            factory,
            tmp.clone(),
            opts,
        ));
        let mut lines = BufReader::new(client_r).lines();
        send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
        let _ = recv_json(&mut lines).await;
        send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"."}})).await;
        let sid = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();
        assert!(sid.starts_with("sid-acc_b-"));
        drop(client_w);
        task.await.unwrap().unwrap();
        sid
    };

    // 第 2 轮：全新路由器以 auto 启动（默认首号是 acc_a），发送 session/load -> 必须精准找回原 acc_b！
    {
        let state = Arc::new(Mutex::new(MockState::default()));
        let factory = Arc::new(MockAcpFactory {
            accounts: vec!["acc_a".into(), "acc_b".into()],
            state,
            trigger_reverse_on_prompt: false,
        });
        let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
        let (router_w, client_r) = tokio::io::duplex(64 * 1024);
        let opts = AcpRouterOptions {
            account_selector: "auto".into(),
            strategy: "spread".into(),
            auto_failover: true,
            dangerously_skip_permissions: false,
            extra_agy_args: vec![],
            order_override: vec![],
            quota_floor_override: None,
        };
        let task = tokio::spawn(run_acp_router_io(
            router_r,
            router_w,
            factory,
            tmp.clone(),
            opts,
        ));
        let mut lines = BufReader::new(client_r).lines();
        send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
        let _ = recv_json(&mut lines).await;
        send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/load","params":{"sessionId":sid_saved}})).await;
        let loaded = recv_json(&mut lines).await;
        assert_eq!(loaded["result"]["loaded"], true);
        assert_eq!(loaded["result"]["account"], "acc_b");
        drop(client_w);
        task.await.unwrap().unwrap();
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn same_session_auto_failover_seamlessly_switches_account_and_preserves_context() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_5_{}", Uuid::new_v4()));
    let state = Arc::new(Mutex::new(MockState::default()));
    // acc_a 第 1 轮成功，第 2 轮触发 429 限流！
    state.lock().unwrap().fail_on_turn.insert("acc_a".into(), 2);

    let factory = Arc::new(MockAcpFactory {
        accounts: vec!["acc_a".into(), "acc_b".into()],
        state: state.clone(),
        trigger_reverse_on_prompt: false,
    });

    let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
    let (router_w, client_r) = tokio::io::duplex(64 * 1024);
    let opts = AcpRouterOptions {
        account_selector: "auto".into(),
        strategy: "sequential".into(),
        auto_failover: true,
        dangerously_skip_permissions: false,
        extra_agy_args: vec![],
        order_override: vec![],
        quota_floor_override: None,
    };
    let task = tokio::spawn(run_acp_router_io(
        router_r,
        router_w,
        factory,
        tmp.clone(),
        opts,
    ));
    let mut lines = BufReader::new(client_r).lines();

    // 1. initialize + session/new -> 落到顺位第 1 号 acc_a
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
    let _ = recv_json(&mut lines).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"E:\\demo","mcpServers":[]}})).await;
    let client_sid = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();
    assert!(client_sid.starts_with("sid-acc_a-"));

    // 2. 设置模式和模型（热切后必须自动同步到 acc_b！）
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":3,"method":"session/set_mode","params":{"sessionId":client_sid,"modeId":"accept-edits"}})).await;
    let _ = recv_json(&mut lines).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":4,"method":"session/set_config_option","params":{"sessionId":client_sid,"configId":"model","value":"claude-opus-5-5"}})).await;
    let _ = recv_json(&mut lines).await;

    // 3. 第 1 轮正常对话（由 acc_a 完成并记录流水）
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":5,"method":"session/prompt","params":{"sessionId":client_sid,"prompt":[{"type":"text","text":"First turn: build parser"}]}}),
    )
    .await;
    let _u1 = recv_json(&mut lines).await;
    let r1 = recv_json(&mut lines).await;
    assert_eq!(r1["id"], 5);
    assert_eq!(r1["result"]["handledBy"], "acc_a");

    // 4. 第 2 轮 acc_a 触发 429 -> 路由器原地无缝切到 acc_b，客户端不报错直接收到 acc_b 回答！
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":6,"method":"session/prompt","params":{"sessionId":client_sid,"prompt":[{"type":"text","text":"Second turn: add tests"}]}}),
    )
    .await;
    let failover_notice = recv_json(&mut lines).await;
    assert_eq!(failover_notice["method"], "session/update");
    assert_eq!(failover_notice["params"]["sessionId"], client_sid);
    assert!(
        failover_notice["params"]["update"]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("自动无缝切换")
    );

    let u2 = recv_json(&mut lines).await;
    assert_eq!(u2["method"], "session/update");
    // 关键：acc_b 内部的 backend_sid 已被自动还原成客户端眼里的 client_sid！
    assert_eq!(u2["params"]["sessionId"], client_sid);
    assert_eq!(u2["params"]["account"], "acc_b");

    let r2 = recv_json(&mut lines).await;
    assert_eq!(r2["id"], 6);
    assert!(r2.get("error").is_none());
    assert_eq!(r2["result"]["handledBy"], "acc_b");

    // 5. 第 3 轮客户端继续用同一个 client_sid 提问，直接粘性落在 acc_b！
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":7,"method":"session/prompt","params":{"sessionId":client_sid,"prompt":[{"type":"text","text":"Third turn"}]}}),
    )
    .await;
    let u3 = recv_json(&mut lines).await;
    assert_eq!(u3["params"]["sessionId"], client_sid);
    assert_eq!(u3["params"]["account"], "acc_b");
    let r3 = recv_json(&mut lines).await;
    assert_eq!(r3["id"], 7);
    assert_eq!(r3["result"]["handledBy"], "acc_b");

    drop(client_w);
    task.await.unwrap().unwrap();

    // 验证 acc_b 确实收到了模式/模型还原以及包含第 1 轮历史的上下文接力摘要！
    let st = state.lock().unwrap();
    assert!(st.received_modes.iter().any(|(a, m)| a == "acc_b" && m == "accept-edits"));
    assert!(
        st.received_configs
            .iter()
            .any(|(a, k, v)| a == "acc_b" && k == "model" && v == "claude-opus-5-5")
    );
    let acc_b_first_prompt = st
        .received_prompts
        .iter()
        .find(|(a, _)| a == "acc_b")
        .map(|(_, p)| p.to_string())
        .unwrap();
    assert!(acc_b_first_prompt.contains("First turn: build parser"));
    assert!(acc_b_first_prompt.contains("Second turn: add tests"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn proactive_quota_floor_breach_triggers_seamless_handoff_before_prompt() {
    let tmp = std::env::temp_dir().join(format!("agy_acp_e2e_6_{}", Uuid::new_v4()));
    let state = Arc::new(Mutex::new(MockState::default()));

    let factory = Arc::new(MockAcpFactory {
        accounts: vec!["acc_a".into(), "acc_b".into()],
        state: state.clone(),
        trigger_reverse_on_prompt: false,
    });

    let (mut client_w, router_r) = tokio::io::duplex(64 * 1024);
    let (router_w, client_r) = tokio::io::duplex(64 * 1024);
    let opts = AcpRouterOptions {
        account_selector: "auto".into(),
        strategy: "sequential".into(),
        auto_failover: true,
        dangerously_skip_permissions: false,
        extra_agy_args: vec![],
        order_override: vec![],
        quota_floor_override: None,
    };
    let task = tokio::spawn(run_acp_router_io(
        router_r,
        router_w,
        factory,
        tmp.clone(),
        opts,
    ));
    let mut lines = BufReader::new(client_r).lines();

    // 1. 初始化 + 建会话 -> 落到 acc_a
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}})).await;
    let _ = recv_json(&mut lines).await;
    send_json(&mut client_w, &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"E:\\demo","mcpServers":[]}})).await;
    let client_sid = recv_json(&mut lines).await["result"]["sessionId"].as_str().unwrap().to_string();

    // 2. 第 1 轮在 acc_a 上成功建立上下文
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":client_sid,"prompt":[{"type":"text","text":"Secret code: NEON-7788"}]}}),
    )
    .await;
    let _u1 = recv_json(&mut lines).await;
    let r1 = recv_json(&mut lines).await;
    assert_eq!(r1["result"]["handledBy"], "acc_a");

    // 3. 模拟第 1 轮后 acc_a 剩余额度掉到 14%（触达 20% 止损线）
    state
        .lock()
        .unwrap()
        .quota_floor_breach
        .insert("acc_a".into(), (14, 20));

    // 4. 第 2 轮发 prompt 前，路由器主动热切到 acc_b，acc_a 绝不会再收到第 2 轮请求！
    send_json(
        &mut client_w,
        &json!({"jsonrpc":"2.0","id":4,"method":"session/prompt","params":{"sessionId":client_sid,"prompt":[{"type":"text","text":"What was the secret code?"}]}}),
    )
    .await;
    let notice = recv_json(&mut lines).await;
    let notice_txt = notice["params"]["update"]["content"]["text"].as_str().unwrap();
    assert!(notice_txt.contains("已触达止损线"), "expected quota-floor notice, got: {notice_txt}");
    let u2 = recv_json(&mut lines).await;
    assert_eq!(u2["params"]["account"], "acc_b");
    let r2 = recv_json(&mut lines).await;
    assert_eq!(r2["id"], 4);
    assert_eq!(r2["result"]["handledBy"], "acc_b");

    drop(client_w);
    task.await.unwrap().unwrap();

    let st = state.lock().unwrap();
    let acc_a_prompts = st.received_prompts.iter().filter(|(a, _)| a == "acc_a").count();
    assert_eq!(acc_a_prompts, 1, "acc_a 触达止损线后不应再收到第 2 轮 prompt");
    let acc_b_prompt = st
        .received_prompts
        .iter()
        .find(|(a, _)| a == "acc_b")
        .map(|(_, p)| p.to_string())
        .unwrap();
    assert!(acc_b_prompt.contains("NEON-7788"), "上下文接力摘要必须带入第 1 轮暗号");

    let _ = std::fs::remove_dir_all(&tmp);
}
