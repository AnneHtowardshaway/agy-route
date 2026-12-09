//! Antigravity 2.39.0+ Closure-Compiler IIFE 作用域桥接（纯 Rust CDP 实现）。
//! 移植自 MIT 上游 `WhiteBr1ck/agy-powertools` (`lib/native-scope-bridge.mjs`)：
//! - `export_closed_bundle_scope`：在 `globalThis.createFileRoute` 上下一次性断点，把闭包内符号批量导出到 `globalThis.__agyScopeExports`，并保留 `Runtime.getProperties([[Scopes]])` 兜底路径。
//! - `install_closed_bundle_hooks`：为 `resolve / segment / menu / sidebarItems` 安装转发 trampoline，并通过 `Debugger.setVariableValue`（含 `evaluateOnCallFrame` 回退）重绑闭包变量，失败自动回滚。

use std::collections::HashSet;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};
use tokio::sync::broadcast::error::RecvError;

use crate::core::cdp_client::CdpClient;

const EXPORT_CHUNK_SIZE: usize = 500;
const EVAL_BATCH_SIZE: usize = 5000;
const HOOK_PAUSE_TIMEOUT_MS: u64 = 2500;

static GROUP_SEQ: AtomicU64 = AtomicU64::new(1);

const RESERVED_IDENTIFIERS: &[&str] = &[
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "arguments",
    "eval",
];

const SKIP_OBJECT_SUBTYPES: &[&str] = &[
    "null",
    "node",
    "array",
    "regexp",
    "date",
    "map",
    "set",
    "weakmap",
    "weakset",
    "error",
    "proxy",
    "promise",
    "typedarray",
    "arraybuffer",
    "dataview",
    "webassemblymemory",
    "wasmvalue",
];

const ANCHOR_EXPRESSION: &str = r#"(() => {
  if (typeof globalThis.createFileRoute === 'function') return globalThis.createFileRoute;
  if (typeof globalThis.createLazyFileRoute === 'function') return globalThis.createLazyFileRoute;
  const router = globalThis.__TSR_ROUTER__;
  if (typeof router?.options?.routeTree?.options?.component === 'function') return router.options.routeTree.options.component;
  const root = typeof document !== 'undefined' ? document.getElementById('root') : null;
  if (root) {
    const key = Object.keys(root).find(k => k.startsWith('__reactContainer$') || k.startsWith('__reactFiber$'));
    let node = key ? root[key]?.current || root[key] : null;
    for (let i = 0; i < 64 && node; i += 1) {
      if (typeof node.elementType === 'function') return node.elementType;
      node = node.child || node.sibling;
    }
  }
  return null;
})()"#;

fn next_object_group(prefix: &str) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = GROUP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{ts}_{seq}")
}

pub(crate) fn is_valid_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_' || first == b'$') {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
}

fn is_reserved_ident(s: &str) -> bool {
    RESERVED_IDENTIFIERS.contains(&s)
}

fn is_exportable_remote_object(val: &Value) -> bool {
    if val
        .get("objectId")
        .and_then(|v| v.as_str())
        .map(str::is_empty)
        .unwrap_or(true)
    {
        return false;
    }
    match val.get("type").and_then(|v| v.as_str()) {
        Some("function") => true,
        Some("object") => match val.get("subtype").and_then(|v| v.as_str()) {
            None | Some("") => true,
            Some(st) => !SKIP_OBJECT_SUBTYPES.contains(&st),
        },
        _ => false,
    }
}

pub(crate) fn sanitize_declared_names(declared_names: &[String]) -> Vec<String> {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for raw in declared_names {
        if raw.starts_with("__agy")
            || !is_valid_ident(raw)
            || is_reserved_ident(raw)
            || !seen.insert(raw.as_str())
        {
            continue;
        }
        unique.push(raw.clone());
    }
    unique
}

fn eval_params(
    expression: &str,
    context_id: Option<i64>,
    return_by_value: bool,
    silent: bool,
    object_group: Option<&str>,
) -> Value {
    let mut map = Map::new();
    map.insert("expression".into(), Value::String(expression.to_string()));
    if let Some(cid) = context_id {
        map.insert("contextId".into(), json!(cid));
    }
    map.insert("returnByValue".into(), Value::Bool(return_by_value));
    map.insert("silent".into(), Value::Bool(silent));
    if let Some(group) = object_group {
        map.insert("objectGroup".into(), Value::String(group.to_string()));
    }
    Value::Object(map)
}

enum PauseOutcome<T> {
    Paused(T),
    Failed(&'static str),
}

/// 在 `globalThis.createFileRoute` 上下一次性 V8 断点并在暂停回调内执行 `on_paused(top_frame)`。
async fn with_create_file_route_pause<T, F, Fut>(
    client: &CdpClient,
    context_id: Option<i64>,
    pause_timeout_ms: u64,
    probe_path: &str,
    on_paused: F,
) -> PauseOutcome<T>
where
    F: FnOnce(Value) -> Fut,
    Fut: Future<Output = Result<T, String>>,
{
    let object_group = next_object_group("__agy_scope_pause");
    let mut debugger_enabled = false;
    let mut breakpoint_id = String::new();

    let outcome = 'attempt: {
        let cfr_res = match client
            .send(
                "Runtime.evaluate",
                eval_params(
                    r#"typeof globalThis.createFileRoute === "function" ? globalThis.createFileRoute : null"#,
                    context_id,
                    false,
                    true,
                    Some(&object_group),
                ),
                Duration::from_secs(10),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => break 'attempt PauseOutcome::Failed("createFileRoute_missing"),
        };

        let Some(cfr_id) = cfr_res["result"]["objectId"]
            .as_str()
            .filter(|s| !s.is_empty())
        else {
            break 'attempt PauseOutcome::Failed("createFileRoute_missing");
        };

        let cfr_props = match client
            .send(
                "Runtime.getProperties",
                json!({
                    "objectId": cfr_id,
                    "ownProperties": false,
                    "generatePreview": false,
                }),
                Duration::from_secs(15),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => break 'attempt PauseOutcome::Failed("function_location_missing"),
        };

        let fn_loc = cfr_props
            .get("internalProperties")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("[[FunctionLocation]]"))
            })
            .and_then(|p| p.pointer("/value/value"));

        let Some(fn_loc) = fn_loc else {
            break 'attempt PauseOutcome::Failed("function_location_missing");
        };
        let script_id = match fn_loc.get("scriptId") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => break 'attempt PauseOutcome::Failed("function_location_missing"),
        };
        let Some(line_number) = fn_loc.get("lineNumber").and_then(|v| v.as_i64()) else {
            break 'attempt PauseOutcome::Failed("function_location_missing");
        };
        let column_number = fn_loc.get("columnNumber").and_then(|v| v.as_i64());

        // 先订阅事件广播，再开启 Debugger 与触发探针，避免错过 Debugger.paused
        let mut evt_rx = client.subscribe_events();

        if client
            .send("Debugger.enable", json!({}), Duration::from_secs(5))
            .await
            .is_err()
        {
            break 'attempt PauseOutcome::Failed("debugger_enable_failed");
        }
        debugger_enabled = true;
        let _ = client
            .send(
                "Debugger.setPauseOnExceptions",
                json!({ "state": "none" }),
                Duration::from_secs(3),
            )
            .await;

        let mut loc = Map::new();
        loc.insert("scriptId".into(), Value::String(script_id.clone()));
        loc.insert("lineNumber".into(), json!(line_number));
        if let Some(col) = column_number {
            loc.insert("columnNumber".into(), json!(col));
        }

        let bp_res = match client
            .send(
                "Debugger.setBreakpoint",
                json!({ "location": Value::Object(loc) }),
                Duration::from_secs(5),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => break 'attempt PauseOutcome::Failed("breakpoint_failed"),
        };
        breakpoint_id = bp_res["breakpointId"].as_str().unwrap_or("").to_string();
        if breakpoint_id.is_empty() {
            break 'attempt PauseOutcome::Failed("breakpoint_failed");
        }

        // 并发触发无副作用探针：它在断点处挂起，直到下方 Debugger.resume 后才返回
        let probe_expr = format!(
            "globalThis.createFileRoute({})",
            serde_json::to_string(probe_path).unwrap_or_else(|_| "\"/__agy_scope_probe\"".into())
        );
        let probe_client = client.clone();
        let probe_params = eval_params(&probe_expr, context_id, false, true, None);
        let probe_handle = tokio::spawn(async move {
            let _ = probe_client
                .send("Runtime.evaluate", probe_params, Duration::from_secs(15))
                .await;
        });

        let wait_ms = pause_timeout_ms.max(200);
        let bp_expected = breakpoint_id.clone();
        let script_expected = script_id.clone();
        let paused_frame = tokio::time::timeout(Duration::from_millis(wait_ms), async move {
            loop {
                match evt_rx.recv().await {
                    Ok(evt) => {
                        if evt.method != "Debugger.paused" {
                            continue;
                        }
                        let hit_ids: Vec<&str> = evt
                            .params
                            .get("hitBreakpoints")
                            .and_then(|v| v.as_array())
                            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
                            .unwrap_or_default();
                        let top_frame = evt
                            .params
                            .get("callFrames")
                            .and_then(|v| v.as_array())
                            .and_then(|arr| arr.first());
                        let Some(frame) = top_frame else {
                            continue;
                        };
                        let frame_script = match frame.pointer("/location/scriptId") {
                            Some(Value::String(s)) => s.clone(),
                            Some(Value::Number(n)) => n.to_string(),
                            _ => String::new(),
                        };
                        let matches_bp = hit_ids.contains(&bp_expected.as_str())
                            || (hit_ids.is_empty() && frame_script == script_expected);
                        if matches_bp {
                            return Some(frame.clone());
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        })
        .await;

        let res = match paused_frame {
            Ok(Some(top_frame)) => match on_paused(top_frame).await {
                Ok(val) => PauseOutcome::Paused(val),
                Err(err) => {
                    tracing::debug!(error = %err, "scope pause handler failed");
                    PauseOutcome::Failed("handler_failed")
                }
            },
            _ => PauseOutcome::Failed("pause_timeout"),
        };

        // 先移除断点并恢复执行，等待探针返回后再在末尾禁用 Debugger
        if !breakpoint_id.is_empty() {
            let bid = std::mem::take(&mut breakpoint_id);
            let _ = client
                .send(
                    "Debugger.removeBreakpoint",
                    json!({ "breakpointId": bid }),
                    Duration::from_secs(3),
                )
                .await;
        }
        let _ = client
            .send("Debugger.resume", json!({}), Duration::from_secs(3))
            .await;
        let _ = tokio::time::timeout(Duration::from_secs(3), probe_handle).await;

        res
    };

    // 兜底清理，确保任何分支都不会遗留断点、挂起状态或对象组引用
    if !breakpoint_id.is_empty() {
        let _ = client
            .send(
                "Debugger.removeBreakpoint",
                json!({ "breakpointId": breakpoint_id }),
                Duration::from_secs(3),
            )
            .await;
    }
    if debugger_enabled {
        let _ = client
            .send("Debugger.resume", json!({}), Duration::from_secs(3))
            .await;
        let _ = client
            .send("Debugger.disable", json!({}), Duration::from_secs(3))
            .await;
    }
    let _ = client
        .send(
            "Runtime.releaseObjectGroup",
            json!({ "objectGroup": object_group }),
            Duration::from_secs(3),
        )
        .await;

    outcome
}

async fn export_scope_via_call_frame(
    client: &CdpClient,
    names: &[String],
    context_id: Option<i64>,
) -> Value {
    let owned_names = names.to_vec();
    let client_for_cb = client.clone();

    let paused = with_create_file_route_pause(
        client,
        context_id,
        HOOK_PAUSE_TIMEOUT_MS,
        "/__agy_scope_export_probe",
        move |top_frame| async move {
            let call_frame_id = top_frame["callFrameId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "missing callFrameId".to_string())?
                .to_string();

            let mut exported: u64 = 0;
            for (batch_idx, slice) in owned_names.chunks(EVAL_BATCH_SIZE).enumerate() {
                let init_bag = if batch_idx == 0 {
                    "const __agy_o=globalThis.__agyScopeExports=Object.create(null);"
                } else {
                    "const __agy_o=globalThis.__agyScopeExports||(globalThis.__agyScopeExports=Object.create(null));"
                };
                let mut checks = String::with_capacity(slice.len() * 32);
                for name in slice {
                    let quoted = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
                    checks.push_str("try{__agy_s(");
                    checks.push_str(&quoted);
                    checks.push(',');
                    checks.push_str(name);
                    checks.push_str(")}catch{}");
                }
                let expression = format!(
                    "(()=>{{{init_bag}const __agy_s=(__agy_k,__agy_v)=>{{if(__agy_v&&__agy_v!==globalThis&&__agy_v!==globalThis[__agy_k]&&(typeof __agy_v==='function'||(typeof __agy_v==='object'&&!Array.isArray(__agy_v))))__agy_o[__agy_k]=__agy_v;}};{checks}return Object.keys(__agy_o).length;}})()"
                );

                let res = client_for_cb
                    .send(
                        "Debugger.evaluateOnCallFrame",
                        json!({
                            "callFrameId": call_frame_id,
                            "expression": expression,
                            "returnByValue": true,
                            "silent": true,
                        }),
                        Duration::from_secs(15),
                    )
                    .await
                    .map_err(|e| e.to_string())?;

                if let Some(exc) = res.get("exceptionDetails").filter(|v| !v.is_null()) {
                    let msg = exc
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("evaluateOnCallFrame failed");
                    return Err(msg.to_string());
                }
                if let Some(n) = res.pointer("/result/value").and_then(|v| v.as_u64()) {
                    exported = n;
                }
            }
            Ok(exported)
        },
    )
    .await;

    match paused {
        PauseOutcome::Paused(exported) => json!({
            "ok": true,
            "exported": exported,
            "mode": "callFrame",
        }),
        PauseOutcome::Failed(reason) => json!({
            "ok": false,
            "exported": 0,
            "reason": reason,
        }),
    }
}

async fn export_scope_via_scopes_fallback(client: &CdpClient, context_id: Option<i64>) -> Value {
    let object_group = next_object_group("__agy_scope_export");
    let result = async {
        let anchor = match client
            .send(
                "Runtime.evaluate",
                eval_params(ANCHOR_EXPRESSION, context_id, false, true, Some(&object_group)),
                Duration::from_secs(10),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => return json!({ "ok": false, "exported": 0, "reason": "anchor_missing" }),
        };
        let Some(anchor_id) = anchor["result"]["objectId"]
            .as_str()
            .filter(|s| !s.is_empty())
        else {
            return json!({ "ok": false, "exported": 0, "reason": "anchor_missing" });
        };

        let anchor_props = match client
            .send(
                "Runtime.getProperties",
                json!({
                    "objectId": anchor_id,
                    "ownProperties": false,
                    "generatePreview": false,
                }),
                Duration::from_secs(15),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => return json!({ "ok": false, "exported": 0, "reason": "scopes_missing" }),
        };
        let scopes_id = anchor_props
            .get("internalProperties")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("[[Scopes]]"))
            })
            .and_then(|p| p.pointer("/value/objectId"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let Some(scopes_id) = scopes_id else {
            return json!({ "ok": false, "exported": 0, "reason": "scopes_missing" });
        };

        let scopes_list = match client
            .send(
                "Runtime.getProperties",
                json!({
                    "objectId": scopes_id,
                    "ownProperties": true,
                    "generatePreview": false,
                }),
                Duration::from_secs(15),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => {
                return json!({ "ok": false, "exported": 0, "reason": "closure_scope_missing" });
            }
        };

        let closure_scope_ids: Vec<String> = scopes_list
            .get("result")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|entry| {
                        let val = entry.get("value")?;
                        let obj_id = val.get("objectId")?.as_str().filter(|s| !s.is_empty())?;
                        let subtype = val.get("subtype").and_then(|v| v.as_str());
                        let typ = val.get("type").and_then(|v| v.as_str());
                        let desc = val.get("description").and_then(|v| v.as_str())?;
                        if (subtype == Some("internal#scope") || typ == Some("object"))
                            && desc.starts_with("Closure")
                        {
                            Some(obj_id.to_string())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        if closure_scope_ids.is_empty() {
            return json!({ "ok": false, "exported": 0, "reason": "closure_scope_missing" });
        }

        let mut seen = HashSet::new();
        let mut exportable: Vec<(String, String)> = Vec::new();
        for scope_id in &closure_scope_ids {
            let Ok(vars) = client
                .send(
                    "Runtime.getProperties",
                    json!({
                        "objectId": scope_id,
                        "ownProperties": true,
                        "generatePreview": false,
                    }),
                    Duration::from_secs(15),
                )
                .await
            else {
                continue;
            };
            if let Some(arr) = vars.get("result").and_then(|v| v.as_array()) {
                for prop in arr {
                    let Some(name) = prop.get("name").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    if name.is_empty()
                        || name.starts_with("__agy")
                        || !is_valid_ident(name)
                        || seen.contains(name)
                    {
                        continue;
                    }
                    let Some(val) = prop.get("value") else {
                        continue;
                    };
                    if !is_exportable_remote_object(val) {
                        continue;
                    }
                    if let Some(oid) = val.get("objectId").and_then(|v| v.as_str()) {
                        seen.insert(name.to_string());
                        exportable.push((name.to_string(), oid.to_string()));
                    }
                }
            }
        }

        let target_res = match client
            .send(
                "Runtime.evaluate",
                eval_params(
                    "(globalThis.__agyScopeExports = Object.create(null))",
                    context_id,
                    false,
                    true,
                    Some(&object_group),
                ),
                Duration::from_secs(10),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => return json!({ "ok": false, "exported": 0, "reason": "target_missing" }),
        };
        let Some(target_id) = target_res["result"]["objectId"]
            .as_str()
            .filter(|s| !s.is_empty())
        else {
            return json!({ "ok": false, "exported": 0, "reason": "target_missing" });
        };

        for slice in exportable.chunks(EXPORT_CHUNK_SIZE) {
            let names: Vec<&str> = slice.iter().map(|(n, _)| n.as_str()).collect();
            let names_json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".into());
            let args: Vec<Value> = slice
                .iter()
                .map(|(_, oid)| json!({ "objectId": oid }))
                .collect();
            let _ = client
                .send(
                    "Runtime.callFunctionOn",
                    json!({
                        "objectId": target_id,
                        "functionDeclaration": format!(
                            "function(){{var n={names_json};for(var i=0;i<n.length;i++)this[n[i]]=arguments[i];}}"
                        ),
                        "arguments": args,
                        "silent": true,
                    }),
                    Duration::from_secs(15),
                )
                .await;
        }

        json!({
            "ok": true,
            "exported": exportable.len(),
            "scopes": closure_scope_ids.len(),
            "mode": "scopes",
        })
    }
    .await;

    let _ = client
        .send(
            "Runtime.releaseObjectGroup",
            json!({ "objectGroup": object_group }),
            Duration::from_secs(3),
        )
        .await;

    result
}

/// 将 Closure-Compiler IIFE 内的闭包符号导出至 `globalThis.__agyScopeExports`。
pub async fn export_closed_bundle_scope(
    client: &CdpClient,
    context_id: Option<i64>,
    declared_names: &[String],
) -> Value {
    let names = sanitize_declared_names(declared_names);
    if !names.is_empty() {
        let fast = export_scope_via_call_frame(client, &names, context_id).await;
        if fast.get("ok").and_then(|v| v.as_bool()) == Some(true)
            && fast.get("exported").and_then(|v| v.as_u64()).unwrap_or(0) > 0
        {
            return fast;
        }
    }
    export_scope_via_scopes_fallback(client, context_id).await
}

async fn rollback_failed_hooks(client: &CdpClient, names: &[String], context_id: Option<i64>) {
    if names.is_empty() {
        return;
    }
    let names_json = serde_json::to_string(names).unwrap_or_else(|_| "[]".into());
    let expr = format!(
        r#"(() => {{
            for (const n of {names_json}) {{
                try {{ delete globalThis.__agyScopeTrampolines?.[n]; }} catch {{}}
                try {{ delete globalThis.__agyScopeHooks?.[n]; }} catch {{}}
            }}
        }})()"#
    );
    let _ = client
        .send(
            "Runtime.evaluate",
            eval_params(&expr, context_id, true, true, None),
            Duration::from_secs(5),
        )
        .await;
}

/// 为可挂钩的闭包函数（`resolve / segment / menu / sidebarItems`）安装转发 trampoline。
pub async fn install_closed_bundle_hooks(
    client: &CdpClient,
    raw_names: &[String],
    context_id: Option<i64>,
) -> Value {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for n in raw_names {
        if is_valid_ident(n) && !is_reserved_ident(n) && seen.insert(n.as_str()) {
            names.push(n.clone());
            if names.len() >= 16 {
                break;
            }
        }
    }
    if names.is_empty() {
        return json!({ "ok": true, "hooked": [], "reused": [] });
    }

    let object_group = next_object_group("__agy_scope_hooks");
    let result = async {
        let names_json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".into());
        let prep_expr = format!(
            r#"(() => {{
                const names = {names_json};
                const exportsObj = globalThis.__agyScopeExports;
                const origs = globalThis.__agyScopeOriginals || (globalThis.__agyScopeOriginals = Object.create(null));
                const hooks = globalThis.__agyScopeHooks || (globalThis.__agyScopeHooks = Object.create(null));
                const tramps = globalThis.__agyScopeTrampolines || (globalThis.__agyScopeTrampolines = Object.create(null));
                const toInstall = [];
                const reused = [];
                for (const name of names) {{
                    if (Object.hasOwn(tramps, name) && typeof origs[name] === 'function') {{
                        hooks[name] = origs[name];
                        reused.push(name);
                        continue;
                    }}
                    const fn = (exportsObj && Object.hasOwn(exportsObj, name) && typeof exportsObj[name] === 'function')
                        ? exportsObj[name]
                        : (typeof globalThis[name] === 'function' ? globalThis[name] : undefined);
                    if (typeof fn !== 'function') continue;
                    origs[name] = fn;
                    hooks[name] = fn;
                    tramps[name] = function(...args) {{
                        const active = hooks[name];
                        return (typeof active === 'function' ? active : fn).apply(this, args);
                    }};
                    toInstall.push(name);
                }}
                return {{ toInstall, reused }};
            }})()"#
        );

        let prep = match client
            .send(
                "Runtime.evaluate",
                eval_params(&prep_expr, context_id, true, true, None),
                Duration::from_secs(10),
            )
            .await
        {
            Ok(v) => v,
            Err(_) => {
                return json!({ "ok": false, "hooked": [], "reused": [], "reason": "prep_failed" });
            }
        };

        let to_install: Vec<String> = prep
            .pointer("/result/value/toInstall")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let reused: Vec<String> = prep
            .pointer("/result/value/reused")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                    .collect()
            })
            .unwrap_or_default();

        if to_install.is_empty() {
            return json!({ "ok": true, "hooked": [], "reused": reused });
        }

        // 在暂停 V8 前预取所有 trampoline 的远程 objectId
        let mut tramp_entries: Vec<(String, String)> = Vec::new();
        for name in &to_install {
            let expr = format!(
                "globalThis.__agyScopeTrampolines[{}]",
                serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into())
            );
            if let Ok(tr_res) = client
                .send(
                    "Runtime.evaluate",
                    eval_params(&expr, context_id, false, true, Some(&object_group)),
                    Duration::from_secs(10),
                )
                .await
            {
                if let Some(oid) = tr_res["result"]["objectId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                {
                    tramp_entries.push((name.clone(), oid.to_string()));
                }
            }
        }
        if tramp_entries.is_empty() {
            rollback_failed_hooks(client, &to_install, context_id).await;
            return json!({
                "ok": false,
                "hooked": [],
                "reused": reused,
                "reason": "trampolines_missing",
            });
        }

        let client_for_cb = client.clone();
        let paused = with_create_file_route_pause(
            client,
            context_id,
            HOOK_PAUSE_TIMEOUT_MS,
            "/__agy_scope_hook_probe",
            move |top_frame| async move {
                let call_frame_id = top_frame["callFrameId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing callFrameId".to_string())?
                    .to_string();

                let closure_indices: Vec<usize> = top_frame
                    .get("scopeChain")
                    .and_then(|v| v.as_array())
                    .map(|chain| {
                        chain
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, item)| {
                                (item.get("type").and_then(|v| v.as_str()) == Some("closure"))
                                    .then_some(idx)
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                let mut hooked = Vec::new();
                for (name, object_id) in &tramp_entries {
                    let mut bound = false;
                    for &scope_number in &closure_indices {
                        if client_for_cb
                            .send(
                                "Debugger.setVariableValue",
                                json!({
                                    "scopeNumber": scope_number,
                                    "variableName": name,
                                    "newValue": { "objectId": object_id },
                                    "callFrameId": call_frame_id,
                                }),
                                Duration::from_secs(5),
                            )
                            .await
                            .is_ok()
                        {
                            bound = true;
                            break;
                        }
                    }
                    if !bound {
                        let name_json = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
                        let assign_expr = format!(
                            "(()=>{{{name}=globalThis.__agyScopeTrampolines[{name_json}];return {name}===globalThis.__agyScopeTrampolines[{name_json}];}})()"
                        );
                        if let Ok(assign_res) = client_for_cb
                            .send(
                                "Debugger.evaluateOnCallFrame",
                                json!({
                                    "callFrameId": call_frame_id,
                                    "expression": assign_expr,
                                    "returnByValue": true,
                                    "silent": true,
                                }),
                                Duration::from_secs(10),
                            )
                            .await
                        {
                            if assign_res.pointer("/result/value").and_then(|v| v.as_bool())
                                == Some(true)
                            {
                                bound = true;
                            }
                        }
                    }
                    if bound {
                        hooked.push(name.clone());
                    }
                }
                Ok(hooked)
            },
        )
        .await;

        let (paused_ok, hooked, pause_reason) = match paused {
            PauseOutcome::Paused(h) => (true, h, ""),
            PauseOutcome::Failed(r) => (false, Vec::new(), r),
        };

        let not_hooked: Vec<String> = to_install
            .iter()
            .filter(|n| !hooked.contains(n))
            .cloned()
            .collect();
        if !not_hooked.is_empty() {
            rollback_failed_hooks(client, &not_hooked, context_id).await;
        }
        if !paused_ok && hooked.is_empty() {
            return json!({
                "ok": false,
                "hooked": [],
                "reused": reused,
                "failed": not_hooked,
                "reason": pause_reason,
            });
        }
        json!({
            "ok": !hooked.is_empty() || !reused.is_empty(),
            "hooked": hooked,
            "reused": reused,
            "failed": not_hooked,
        })
    }
    .await;

    let _ = client
        .send(
            "Runtime.releaseObjectGroup",
            json!({ "objectGroup": object_group }),
            Duration::from_secs(3),
        )
        .await;

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_declared_names_filters_reserved_and_internal_prefixes() {
        let input: Vec<String> = vec![
            "kS",
            "hid",
            "kS",
            "return",
            "if",
            "class",
            "__agyInternal",
            "123bad",
            "a-b",
            "$ok_1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(sanitize_declared_names(&input), vec!["kS", "hid", "$ok_1"]);
    }
}
