//! 标准 Model Context Protocol (MCP) JSON-RPC 2.0 over stdio 服务端（零 Node/Python 依赖）。
//!
//! 暴露 6 个面向多账号并发编排的工具：
//! - `agy_list_accounts`：列出全部健康可派发账号（别名、编排顺位、5H/周余量、专属隔离端口）
//! - `agy_run`：同步派发指定账号（支持别名 / 邮箱 / `"next"`）执行 `agy` 任务并返回结构化结果与 `conversation_id`
//! - `agy_spawn`：异步并发拉起一个独立账号的 `agy` worker，立即返回 `job_id`
//! - `agy_status`：查询单个或全部后台 worker 的实时状态与结果
//! - `agy_wait`：等待一个或多个 `job_id` 完成并汇总结果
//! - `agy_kill`：终止指定后台 worker

use std::io::{BufRead, Write};

use anyhow::Result;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::core::mcp_runner::{AgyExecRequest, McpJobManager};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// 返回全部 MCP 工具定义清单（供 `tools/list` 响应及单测校验）。
pub fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "agy_list_accounts",
            "description": "List all healthy Antigravity accounts managed by agy-route with their short alias, relay queue order, 5h/weekly quota percentages, and dedicated isolated proxy port (:109XX). Call this first to inspect available worker accounts.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "agy_run",
            "description": "Synchronously run a prompt on an isolated `agy` CLI worker bound to a specific account's dedicated :109XX proxy (zero cross-account leak; safely borrows and restores system Keyring in ~1.5s without interrupting the IDE). Defaults to read-only `plan` mode; pass mode=\"auto\" or dangerously_skip_permissions=true to allow file edits/commands. Write modes follow a single-writer relay per git repository: if another running write job already holds the same repo (cwd or add_dirs, including parent/child dirs), the call is rejected with that job_id — agy_wait for it, then hand off. Supports multi-turn resume via conversation_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "account": {
                        "type": "string",
                        "description": "Target account selector: short alias (e.g. 'a', 'work'), email prefix, full email, 1-based index, or 'next' (auto-pick next healthy account in relay order). Omit to use current active account."
                    },
                    "prompt": {
                        "type": "string",
                        "description": "Prompt/task to send to the `agy` CLI worker."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Working directory path for the worker (defaults to current working directory)."
                    },
                    "model": {
                        "type": "string",
                        "description": "Optional model override passed via --model."
                    },
                    "effort": {
                        "type": "string",
                        "enum": ["low", "medium", "high", "xhigh", "max"],
                        "description": "Optional reasoning effort level."
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["plan", "accept-edits", "auto"],
                        "description": "Execution mode. Defaults to 'plan' (read-only/review safe mode). Pass 'accept-edits' or 'auto' for write access."
                    },
                    "dangerously_skip_permissions": {
                        "type": "boolean",
                        "description": "Set true to auto-approve tool calls (--dangerously-skip-permissions). Default false."
                    },
                    "conversation_id": {
                        "type": "string",
                        "description": "Optional previous conversation_id to continue/resume an earlier worker session."
                    },
                    "add_dirs": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional extra directories added to workspace (--add-dir)."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "minimum": 15,
                        "maximum": 2700,
                        "description": "Execution timeout in seconds (default 300, hard cap 2700 = 45 minutes)."
                    }
                },
                "required": ["prompt"]
            }
        },
        {
            "name": "agy_spawn",
            "description": "Spawn a background isolated `agy` CLI worker on a chosen account (:109XX isolated proxy) and return its job_id immediately after the ~1.5s auth handshake completes and system Keyring is restored. Use this to run multiple accounts in parallel for read-only `plan` work (e.g., review on account B while analysing on account C), then collect results with agy_status / agy_wait. Write modes allow only one running write job per git repository (single-writer relay); a conflicting write spawn is rejected with the holder's job_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "account": {
                        "type": "string",
                        "description": "Target account selector: alias, email prefix, full email, index, or 'next'. Omit for current account."
                    },
                    "prompt": {
                        "type": "string",
                        "description": "Prompt/task for the background `agy` worker."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Working directory path."
                    },
                    "model": { "type": "string" },
                    "effort": {
                        "type": "string",
                        "enum": ["low", "medium", "high", "xhigh", "max"]
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["plan", "accept-edits", "auto"]
                    },
                    "dangerously_skip_permissions": { "type": "boolean" },
                    "conversation_id": { "type": "string" },
                    "add_dirs": {
                        "type": "array",
                        "items": { "type": "string" }
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "minimum": 15,
                        "maximum": 2700
                    }
                },
                "required": ["prompt"]
            }
        },
        {
            "name": "agy_status",
            "description": "Check status and outputs of a specific background job_id or list all jobs spawned in this MCP session.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": {
                        "type": "string",
                        "description": "Optional job_id returned by agy_spawn. Omit to list all jobs."
                    }
                }
            }
        },
        {
            "name": "agy_wait",
            "description": "Wait for one or more background job_ids (spawned via agy_spawn) to finish and return their full responses and conversation_ids.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1,
                        "description": "List of job_ids to wait for."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 2730,
                        "description": "Max seconds to wait before returning current snapshots (default 300)."
                    }
                },
                "required": ["job_ids"]
            }
        },
        {
            "name": "agy_kill",
            "description": "Terminate a running background `agy` worker job by job_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": {
                        "type": "string",
                        "description": "The job_id to terminate."
                    }
                },
                "required": ["job_id"]
            }
        }
    ])
}

/// 处理单条 JSON-RPC 2.0 请求；通知类消息返回 `None`（不写响应）。
pub async fn handle_mcp_request(manager: &McpJobManager, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // 无 id 属于 JSON-RPC Notification，按规范绝不返回响应
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id_val = id.unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "agy-route",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "Use agy_list_accounts to inspect healthy isolated Antigravity accounts, agy_run for synchronous single-account tasks, or agy_spawn + agy_wait to orchestrate multiple isolated `agy` CLI workers in parallel."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": mcp_tool_definitions()
        })),
        "tools/call" => {
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            Ok(dispatch_tool_call(manager, tool_name, args).await)
        }
        other => Err((-32601i64, format!("Method not found: {other}"))),
    };

    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": res
        }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": {
                "code": code,
                "message": message
            }
        }),
    })
}

fn tool_ok_json(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_err_text(msg: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": msg.into() }],
        "isError": true
    })
}

async fn dispatch_tool_call(manager: &McpJobManager, tool_name: &str, args: Value) -> Value {
    match tool_name {
        "agy_list_accounts" => match manager.list_dispatchable_accounts() {
            Ok(v) => tool_ok_json(v),
            Err(e) => tool_err_text(format!("读取账号列表失败: {e}")),
        },
        "agy_run" => match serde_json::from_value::<AgyExecRequest>(args) {
            Ok(req) => match manager.run_sync(req).await {
                Ok(snap) => {
                    let is_err = snap.status != "completed";
                    let text = serde_json::to_string_pretty(&snap).unwrap_or_default();
                    json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": is_err
                    })
                }
                Err(e) => tool_err_text(format!("执行 agy_run 失败: {e}")),
            },
            Err(e) => tool_err_text(format!("参数格式错误: {e}")),
        },
        "agy_spawn" => match serde_json::from_value::<AgyExecRequest>(args) {
            Ok(req) => match manager.spawn_job(req).await {
                Ok(snap) => tool_ok_json(serde_json::to_value(snap).unwrap_or(Value::Null)),
                Err(e) => tool_err_text(format!("拉起后台 agy worker 失败: {e}")),
            },
            Err(e) => tool_err_text(format!("参数格式错误: {e}")),
        },
        "agy_status" => {
            let jid = args.get("job_id").and_then(|v| v.as_str());
            let snaps = manager.get_status(jid).await;
            tool_ok_json(json!({
                "count": snaps.len(),
                "jobs": snaps
            }))
        }
        "agy_wait" => {
            let ids: Vec<String> = args
                .get("job_ids")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if ids.is_empty() {
                return tool_err_text("参数 job_ids 不能为空数组");
            }
            let wait_secs = args
                .get("timeout_secs")
                .and_then(|v| v.as_u64())
                .unwrap_or(300);
            let snaps = manager.wait_jobs(&ids, wait_secs).await;
            tool_ok_json(json!({
                "count": snaps.len(),
                "jobs": snaps
            }))
        }
        "agy_kill" => {
            let jid = args.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
            if jid.trim().is_empty() {
                return tool_err_text("参数 job_id 不能为空");
            }
            match manager.kill_job(jid).await {
                Ok(snap) => tool_ok_json(serde_json::to_value(snap).unwrap_or(Value::Null)),
                Err(e) => tool_err_text(format!("终止任务失败: {e}")),
            }
        }
        other => tool_err_text(format!("未知工具名: {other}")),
    }
}

/// 运行标准 MCP JSON-RPC 2.0 over stdio 主循环（stdout 严格仅输出 JSON-RPC 帧）。
pub async fn run_stdio_mcp_server() -> Result<()> {
    let manager = McpJobManager::new();
    let (line_tx, mut line_rx) = mpsc::unbounded_channel::<String>();

    // 独立 OS 线程阻塞读取 stdin，避免 Windows 下异步 stdin 退出阻塞
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let locked = stdin.lock();
        for line_res in locked.lines() {
            match line_res {
                Ok(l) => {
                    if line_tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    // 独立 stdout 写协程 + 每请求 tokio::spawn 并发处理，彻底消除 agy_run / agy_wait 引起的 Head-of-Line Blocking
    let (resp_tx, mut resp_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let writer_handle = tokio::spawn(async move {
        while let Some(payload) = resp_rx.recv().await {
            let Ok(s) = serde_json::to_string(&payload) else {
                continue;
            };
            let mut out = std::io::stdout().lock();
            if out.write_all(s.as_bytes()).is_err()
                || out.write_all(b"\n").is_err()
                || out.flush().is_err()
            {
                break;
            }
        }
    });

    while let Some(line) = line_rx.recv().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {
                        "code": -32700,
                        "message": format!("Parse error: {e}")
                    }
                });
                let _ = resp_tx.send(err_resp);
                continue;
            }
        };

        let mgr = manager.clone();
        let tx = resp_tx.clone();
        tokio::spawn(async move {
            if let Some(resp) = handle_mcp_request(&mgr, &req).await {
                let _ = tx.send(resp);
            }
        });
    }

    drop(resp_tx);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), writer_handle).await;

    // 客户端关闭后优雅终止所有残留后台 worker
    manager.kill_all_running().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mcp_protocol_initialize_and_tools_list_roundtrip() {
        let mgr = McpJobManager::new();
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": { "name": "test", "version": "1.0" } }
        });
        let init_resp = handle_mcp_request(&mgr, &init_req).await.unwrap();
        assert_eq!(init_resp["id"], 1);
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "agy-route");
        assert_eq!(init_resp["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);

        // Notification 不应回包
        let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_mcp_request(&mgr, &notif).await.is_none());

        // tools/list 应完整暴露 6 个工具
        let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let list_resp = handle_mcp_request(&mgr, &list_req).await.unwrap();
        let names: Vec<&str> = list_resp["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "agy_list_accounts",
                "agy_run",
                "agy_spawn",
                "agy_status",
                "agy_wait",
                "agy_kill"
            ]
        );
    }
}
