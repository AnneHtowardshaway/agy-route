//! 纯 Rust 只读解析 Antigravity 2.x 本地会话数据库（`~/.gemini/antigravity/conversations/<id>.db`）与
//! `transcript.jsonl`，零 Node.js 依赖、零外网请求，毫秒级产出 100% 兼容原版完整前端的
//! `state`（上下文明细分类饼图、速度/TTFT、每轮耗时、工具分组、进度球）、`dashboard` 与 `sessions.search`。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionLiveTelemetry {
    pub conversation_id: String,
    pub model_name: String,
    pub used_tokens: u64,
    pub max_tokens: u64,
    pub used_percent: f64,
    pub last_tps: Option<f64>,
    pub avg_tps: Option<f64>,
    pub last_ttft_ms: Option<f64>,
    pub last_output_tokens: u64,
    pub request_count: usize,
    pub cache_hit_percent: Option<f64>,
}

pub fn app_data_dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("ANTIGRAVITY_APP_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    dirs::home_dir().map(|h| h.join(".gemini").join("antigravity"))
}

fn known_model_name(model_enum: i64) -> Option<&'static str> {
    match model_enum {
        342 => Some("GPT-OSS 120B (Medium)"),
        1016 => Some("Gemini 3.1 Pro (High)"),
        1026 => Some("Claude Opus 4.6 (Thinking)"),
        1035 => Some("Claude Sonnet 4.6 (Thinking)"),
        1071 => Some("Gemini 3.6 Flash (High)"),
        1132 => Some("Gemini 3.5 Flash (High)"),
        1298 => Some("Gemini 3.7 Flash"),
        1318 | 1320 => Some("Gemini 3.8 Flash"),
        1319 => Some("Gemini 3.8 Flash (Medium)"),
        1401 => Some("Claude Opus 5.5 (Medium)"),
        1402 => Some("Claude Opus 5.5 (High)"),
        1417 => Some("Gemini 4 Argon (High)"),
        1418 => Some("Gemini 4 Argon (Medium)"),
        1419 => Some("Gemini 4 Argon (Low)"),
        1427 => Some("Gemini 4 Carbon (High)"),
        1437 => Some("Gemini 4 Carbon (Medium)"),
        1525 | 1530 => Some("Gemini 4 Hydrogen (High)"),
        1526 => Some("Gemini 4 Hydrogen (Medium)"),
        1528 => Some("Gemini 4 Hydrogen (XHigh)"),
        1532 => Some("Gemini 4 Neon (High)"),
        1533 => Some("Gemini 4 Neon (Medium)"),
        1535 => Some("Gemini 4 Neon (XHigh)"),
        1537 => Some("Orchestrator (Neon)"),
        1668 => Some("Orchestrator (Argon)"),
        1669 => Some("Gemini 4 Hydrogen (Orchestrator)"),
        _ => None,
    }
}

pub fn estimate_model_context_window(model: &str) -> u64 {
    let id = model
        .trim()
        .rsplit("::")
        .next()
        .unwrap_or(model)
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    if id.contains("gemini")
        || id.starts_with("gpt-4.1")
        || id.starts_with("gpt-5.4")
        || id.starts_with("gpt-6")
    {
        1_000_000
    } else if id.starts_with("gpt-5") {
        400_000
    } else if id.contains("claude") || id.starts_with("o3") || id.starts_with("o4") {
        200_000
    } else if id.contains("gpt-4o") || id.contains("deepseek") {
        128_000
    } else {
        200_000
    }
}

fn short_model_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let base = trimmed.split('(').next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        trimmed.to_string()
    } else {
        base.to_string()
    }
}

/// 单一数据源的模型公开 API 标准单价（每百万 Token，USD）：
/// `(input, cache_read, output)`，按 2026-12-01 后官方正式标准价对齐，
/// 与 `default_pricing_rates_json()` 共用同一口径，避免费用统计与价格表出现两套账。
fn lookup_model_unit_rates(model: &str) -> (f64, f64, f64) {
    let m = model.to_ascii_lowercase();
    if m.contains("opus") {
        (5.0, 0.50, 25.0)
    } else if m.contains("sonnet") {
        (3.0, 0.30, 15.0)
    } else if m.contains("carbon") || m.contains("argon") {
        // Gemini 4 旗舰深推理档（2026-12-01 优惠结束后正式标准价 $4 / $20，Argon 同档并入 Carbon）
        (4.0, 0.20, 20.0)
    } else if m.contains("neon") {
        // Gemini 4 中档高频 Agent 模型（$3 / $15）
        (3.0, 0.15, 15.0)
    } else if m.contains("hydrogen") {
        // Gemini 4 轻量高速档（$1.50 / $7.50）
        (1.5, 0.075, 7.5)
    } else if m.contains("flash") {
        // Gemini 3.5~3.8 Flash
        (0.3, 0.03, 2.5)
    } else if m.contains("gpt-oss") {
        (0.5, 0.05, 2.0)
    } else if m.contains("3.1-pro") || m.contains("3.1 pro") || m.contains("gemini") {
        (2.0, 0.20, 12.0)
    } else {
        (2.0, 0.10, 10.0)
    }
}

/// 按官方标准 API 价格估算单次请求费用（USD），供总览与每轮费用统计使用。
fn estimate_request_cost_usd(model: &str, input: u64, cache_read: u64, output: u64) -> f64 {
    let (in_p, cache_p, out_p) = lookup_model_unit_rates(model);
    let usd = (input as f64 * in_p + cache_read as f64 * cache_p + output as f64 * out_p)
        / 1_000_000.0;
    (usd * 100_000.0).round() / 100_000.0
}

// ---------- 零依赖极简 Protobuf Wire 解析器 ----------

#[derive(Clone, Debug)]
enum PbVal<'a> {
    Varint(i64),
    Bytes(&'a [u8]),
}

fn parse_pb_fields<'a>(data: &'a [u8]) -> HashMap<u32, Vec<PbVal<'a>>> {
    let mut map: HashMap<u32, Vec<PbVal<'a>>> = HashMap::new();
    let mut pos = 0usize;

    let read_varint = |buf: &[u8], idx: &mut usize| -> Option<u64> {
        let mut val = 0u64;
        let mut shift = 0u32;
        while *idx < buf.len() && shift < 70 {
            let b = buf[*idx];
            *idx += 1;
            if shift < 64 {
                val |= ((b & 0x7F) as u64) << shift;
            }
            if (b & 0x80) == 0 {
                return Some(val);
            }
            shift += 7;
        }
        None
    };

    while pos < data.len() {
        let Some(tag) = read_varint(data, &mut pos) else {
            break;
        };
        let field_num = (tag >> 3) as u32;
        let wire_type = (tag & 0x07) as u8;
        if field_num == 0 {
            break;
        }
        let val = match wire_type {
            0 => {
                let Some(v) = read_varint(data, &mut pos) else {
                    break;
                };
                PbVal::Varint(v as i64)
            }
            1 => {
                if pos + 8 > data.len() {
                    break;
                }
                let slice = &data[pos..pos + 8];
                pos += 8;
                PbVal::Bytes(slice)
            }
            2 => {
                let Some(len) = read_varint(data, &mut pos) else {
                    break;
                };
                let Some(end) = usize::try_from(len)
                    .ok()
                    .and_then(|n| pos.checked_add(n))
                    .filter(|&e| e <= data.len())
                else {
                    break;
                };
                let slice = &data[pos..end];
                pos = end;
                PbVal::Bytes(slice)
            }
            5 => {
                if pos + 4 > data.len() {
                    break;
                }
                let slice = &data[pos..pos + 4];
                pos += 4;
                PbVal::Bytes(slice)
            }
            _ => break,
        };
        map.entry(field_num).or_default().push(val);
    }

    map
}

fn pb_first_i64(map: &HashMap<u32, Vec<PbVal<'_>>>, field: u32) -> Option<i64> {
    map.get(&field)?.iter().find_map(|v| match v {
        PbVal::Varint(n) => Some(*n),
        _ => None,
    })
}

fn pb_first_bytes<'a>(map: &'a HashMap<u32, Vec<PbVal<'a>>>, field: u32) -> Option<&'a [u8]> {
    map.get(&field)?.iter().find_map(|v| match v {
        PbVal::Bytes(b) => Some(*b),
        _ => None,
    })
}

fn pb_string(map: &HashMap<u32, Vec<PbVal<'_>>>, field: u32) -> String {
    pb_first_bytes(map, field)
        .and_then(|b| std::str::from_utf8(b).ok())
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn pb_duration_ms(bytes: &[u8]) -> Option<f64> {
    let m = parse_pb_fields(bytes);
    let secs = pb_first_i64(&m, 1).unwrap_or(0) as f64;
    let nanos = pb_first_i64(&m, 2).unwrap_or(0) as f64;
    let ms = secs * 1000.0 + nanos / 1_000_000.0;
    if ms.is_finite() && ms > 0.0 {
        Some(ms)
    } else {
        None
    }
}

fn decode_packed_step_indices(vals: &[PbVal<'_>]) -> Vec<i64> {
    let mut out = Vec::new();
    for v in vals {
        match v {
            PbVal::Varint(n) => out.push(*n),
            PbVal::Bytes(b) => {
                let mut idx: i64 = 0;
                let mut shift = 0u32;
                for &byte in *b {
                    idx |= ((byte & 0x7F) as i64) << shift;
                    if (byte & 0x80) != 0 {
                        shift += 7;
                    } else {
                        out.push(idx);
                        idx = 0;
                        shift = 0;
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
struct CtxChild {
    label: String,
    tokens: u64,
}

#[derive(Clone, Debug, Default)]
struct CtxCategory {
    label: String,
    tokens: u64,
    children: Vec<CtxChild>,
}

#[derive(Clone, Debug, Default)]
struct DecodedGen {
    idx: i64,
    model_name: String,
    step_indices: Vec<i64>,
    error: String,
    input_tokens: u64,
    cache_read_tokens: u64,
    output_tokens: u64,
    thinking_tokens: u64,
    response_tokens: u64,
    ttft_ms: Option<f64>,
    streaming_ms: Option<f64>,
    ctx_used_tokens: Option<u64>,
    ctx_max_tokens: Option<u64>,
    ctx_categories: Vec<CtxCategory>,
}

fn decode_generation_blob(idx: i64, blob: &[u8]) -> DecodedGen {
    let root = parse_pb_fields(blob);
    let step_indices = root
        .get(&2)
        .map(|v| decode_packed_step_indices(v))
        .unwrap_or_default();
    let error = pb_string(&root, 5);

    let Some(chat_bytes) = pb_first_bytes(&root, 1) else {
        return DecodedGen {
            idx,
            step_indices,
            error,
            ..Default::default()
        };
    };
    let chat = parse_pb_fields(chat_bytes);

    let model_enum = pb_first_i64(&chat, 3).unwrap_or(0);
    let model_name = {
        let s21 = pb_string(&chat, 21);
        if !s21.is_empty() {
            s21
        } else {
            let s19 = pb_string(&chat, 19);
            if !s19.is_empty() {
                s19
            } else {
                known_model_name(model_enum).unwrap_or("").to_string()
            }
        }
    };

    let (input_tokens, cache_read_tokens, output_tokens, thinking_tokens, response_tokens) =
        pb_first_bytes(&chat, 4)
            .map(|u_bytes| {
                let u = parse_pb_fields(u_bytes);
                (
                    pb_first_i64(&u, 2).unwrap_or(0).max(0) as u64,
                    pb_first_i64(&u, 5).unwrap_or(0).max(0) as u64,
                    pb_first_i64(&u, 3).unwrap_or(0).max(0) as u64,
                    pb_first_i64(&u, 9).unwrap_or(0).max(0) as u64,
                    pb_first_i64(&u, 10).unwrap_or(0).max(0) as u64,
                )
            })
            .unwrap_or((0, 0, 0, 0, 0));

    let ttft_ms = pb_first_bytes(&chat, 11).and_then(pb_duration_ms);
    let streaming_ms = pb_first_bytes(&chat, 12).and_then(pb_duration_ms);

    let (ctx_used_tokens, ctx_max_tokens, ctx_categories) = pb_first_bytes(&chat, 9)
        .and_then(|start_bytes| {
            let start = parse_pb_fields(start_bytes);
            pb_first_bytes(&start, 10).map(|ctx_bytes| {
                let ctx = parse_pb_fields(ctx_bytes);
                let used = pb_first_i64(&ctx, 1).filter(|&v| v > 0).map(|v| v as u64);
                let max = pb_first_i64(&ctx, 4).filter(|&v| v > 0).map(|v| v as u64);
                let mut cats = Vec::new();
                if let Some(bd_bytes) = pb_first_bytes(&ctx, 3) {
                    let bd = parse_pb_fields(bd_bytes);
                    if let Some(groups) = bd.get(&1) {
                        for gv in groups {
                            if let PbVal::Bytes(gb) = gv {
                                let g = parse_pb_fields(gb);
                                let label = pb_string(&g, 1);
                                let tokens = pb_first_i64(&g, 4).unwrap_or(0).max(0) as u64;
                                let mut children = Vec::new();
                                if let Some(ch_list) = g.get(&5) {
                                    for cv in ch_list {
                                        if let PbVal::Bytes(cb) = cv {
                                            let c = parse_pb_fields(cb);
                                            let cl = pb_string(&c, 1);
                                            let ct =
                                                pb_first_i64(&c, 3).unwrap_or(0).max(0) as u64;
                                            if !cl.is_empty() && ct > 0 {
                                                children.push(CtxChild {
                                                    label: cl,
                                                    tokens: ct,
                                                });
                                            }
                                        }
                                    }
                                }
                                if !label.is_empty() && tokens > 0 {
                                    cats.push(CtxCategory {
                                        label,
                                        tokens,
                                        children,
                                    });
                                }
                            }
                        }
                    }
                }
                (used, max, cats)
            })
        })
        .unwrap_or((None, None, Vec::new()));

    DecodedGen {
        idx,
        model_name,
        step_indices,
        error,
        input_tokens,
        cache_read_tokens,
        output_tokens,
        thinking_tokens,
        response_tokens,
        ttft_ms,
        streaming_ms,
        ctx_used_tokens,
        ctx_max_tokens,
        ctx_categories,
    }
}

#[derive(Clone, Debug, Default)]
struct StepTime {
    created_ms: Option<f64>,
    started_ms: Option<f64>,
    finished_ms: Option<f64>,
    completed_ms: Option<f64>,
}

fn decode_workspace_meta(blob: &[u8]) -> Option<Value> {
    let root = parse_pb_fields(blob);
    for v in root.get(&1)? {
        if let PbVal::Bytes(b) = v {
            let w = parse_pb_fields(b);
            let uri = {
                let s1 = pb_string(&w, 1);
                if !s1.is_empty() { s1 } else { pb_string(&w, 2) }
            };
            if uri.is_empty() {
                continue;
            }
            let mut p = if let Some(after_scheme) = uri.strip_prefix("file://") {
                let unescaped = after_scheme
                    .replace("%3A", ":")
                    .replace("%3a", ":")
                    .replace("%20", " ")
                    .replace('\\', "/");
                let b = unescaped.as_bytes();
                if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
                    unescaped[1..].to_string()
                } else {
                    unescaped
                }
            } else {
                uri.replace("%3A", ":")
                    .replace("%3a", ":")
                    .replace("%20", " ")
                    .replace('\\', "/")
            };
            if p.ends_with('/') && p.len() > 1 {
                p.pop();
            }
            let name = p.rsplit('/').next().unwrap_or(&p).to_string();
            return Some(json!({ "name": name, "path": p }));
        }
    }
    None
}

fn file_mtime_millis(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn file_stamp(db_path: &Path) -> String {
    let main_m = fs::metadata(db_path)
        .map(|m| format!("{}:{}", file_mtime_millis(db_path), m.len()))
        .unwrap_or_default();
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let wal_m = fs::metadata(&wal_path)
        .map(|m| format!("{}:{}", file_mtime_millis(&wal_path), m.len()))
        .unwrap_or_default();
    format!("{main_m}|{wal_m}")
}

fn find_most_recent_conversation_db(app_dir: &Path) -> Option<(String, PathBuf)> {
    let conv_dir = app_dir.join("conversations");
    let entries = fs::read_dir(&conv_dir).ok()?;

    let mut best: Option<(u128, String, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("db"))
            .unwrap_or(false)
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let wal_path = PathBuf::from(format!("{}-wal", path.display()));
        let latest_ts = file_mtime_millis(&path).max(file_mtime_millis(&wal_path));
        if best.as_ref().map(|b| latest_ts > b.0).unwrap_or(true) {
            best = Some((latest_ts, stem.to_string(), path));
        }
    }
    best.map(|(_, id, p)| (id, p))
}

struct TelemetryCache {
    db_path: PathBuf,
    stamp: String,
    value: SessionLiveTelemetry,
}

static TELEMETRY_CACHE: OnceLock<Mutex<Option<TelemetryCache>>> = OnceLock::new();

pub fn read_latest_session_telemetry(preferred_model: Option<&str>) -> Option<SessionLiveTelemetry> {
    let app_dir = app_data_dir()?;
    let (conv_id, db_path) = find_most_recent_conversation_db(&app_dir)?;
    let stamp = file_stamp(&db_path);

    let cache = TELEMETRY_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(ref c) = *guard {
            if c.db_path == db_path && c.stamp == stamp {
                return Some(c.value.clone());
            }
        }
    }

    let parsed = parse_conversation_db(&conv_id, &db_path, preferred_model)?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(TelemetryCache {
            db_path,
            stamp,
            value: parsed.clone(),
        });
    }
    Some(parsed)
}

pub fn parse_conversation_db(
    conv_id: &str,
    db_path: &Path,
    preferred_model: Option<&str>,
) -> Option<SessionLiveTelemetry> {
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(400));

    let mut stmt = conn
        .prepare("SELECT idx, data FROM gen_metadata ORDER BY idx ASC")
        .ok()?;
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)))
        .ok()?;

    let mut gens = Vec::new();
    for item in rows.flatten() {
        let g = decode_generation_blob(item.0, &item.1);
        if g.input_tokens > 0
            || g.cache_read_tokens > 0
            || g.output_tokens > 0
            || g.ctx_used_tokens.is_some()
        {
            gens.push(g);
        }
    }
    if gens.is_empty() {
        return None;
    }

    let mut last_model = String::new();
    let mut latest_used: u64 = 0;
    let mut latest_max: Option<u64> = None;
    let mut last_tps: Option<f64> = None;
    let mut last_ttft_ms: Option<f64> = None;
    let mut last_output_tokens: u64 = 0;
    let mut total_stream_out: u64 = 0;
    let mut total_stream_ms: f64 = 0.0;
    let mut total_input: u64 = 0;
    let mut total_cache_read: u64 = 0;

    for g in &gens {
        if !g.model_name.is_empty() {
            last_model = g.model_name.clone();
        }
        let provider_in = g.input_tokens + g.cache_read_tokens;
        if provider_in > 0 {
            latest_used = provider_in;
            total_input += g.input_tokens;
            total_cache_read += g.cache_read_tokens;
        } else if let Some(est) = g.ctx_used_tokens {
            latest_used = est;
        }
        if let Some(mx) = g.ctx_max_tokens {
            latest_max = Some(mx);
        }
        if g.output_tokens > 0 {
            last_output_tokens = g.output_tokens;
            if let Some(ms) = g.streaming_ms.filter(|&m| m >= 80.0) {
                let tps = (g.output_tokens as f64) * 1000.0 / ms;
                if tps.is_finite() && tps > 0.1 && tps < 5000.0 {
                    last_tps = Some((tps * 10.0).round() / 10.0);
                    total_stream_out += g.output_tokens;
                    total_stream_ms += ms;
                }
            }
        }
        if let Some(ttft) = g.ttft_ms {
            last_ttft_ms = Some(ttft.round());
        }
    }

    let effective_model = if !last_model.is_empty() {
        short_model_label(&last_model)
    } else if let Some(pref) = preferred_model.filter(|s| !s.trim().is_empty()) {
        short_model_label(pref)
    } else {
        "Antigravity".into()
    };

    let max_tokens = latest_max
        .filter(|&m| m >= latest_used && m >= 8_192)
        .unwrap_or_else(|| estimate_model_context_window(&effective_model).max(latest_used));

    let used_percent = if max_tokens > 0 {
        (((latest_used as f64) / (max_tokens as f64)) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let used_percent = (used_percent * 10.0).round() / 10.0;

    let avg_tps = if total_stream_ms > 100.0 && total_stream_out > 0 {
        Some((((total_stream_out as f64) * 1000.0 / total_stream_ms) * 10.0).round() / 10.0)
    } else {
        last_tps
    };

    let denom = total_input + total_cache_read;
    let cache_hit_percent = if denom > 0 {
        Some((((total_cache_read as f64) / (denom as f64)) * 1000.0).round() / 10.0)
    } else {
        None
    };

    Some(SessionLiveTelemetry {
        conversation_id: conv_id.to_string(),
        model_name: effective_model,
        used_tokens: latest_used,
        max_tokens,
        used_percent,
        last_tps,
        avg_tps,
        last_ttft_ms,
        last_output_tokens,
        request_count: gens.len(),
        cache_hit_percent,
    })
}

// ---------- 完整 Powertools 契约：state / dashboard / sessions.search ----------

fn read_db_full(db_path: &Path) -> Option<(Vec<DecodedGen>, HashMap<i64, StepTime>, Option<Value>)> {
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(500));

    let mut gens = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT idx, data FROM gen_metadata ORDER BY idx ASC") {
        if let Ok(rows) =
            stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)))
        {
            for (idx, blob) in rows.flatten() {
                gens.push(decode_generation_blob(idx, &blob));
            }
        }
    }

    let mut times = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT idx, metadata FROM steps ORDER BY idx ASC") {
        if let Ok(rows) =
            stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)))
        {
            for (idx, meta) in rows.flatten() {
                let f = parse_pb_fields(&meta);
                times.insert(
                    idx,
                    StepTime {
                        created_ms: pb_first_bytes(&f, 1).and_then(pb_duration_ms),
                        finished_ms: pb_first_bytes(&f, 7).and_then(pb_duration_ms),
                        completed_ms: pb_first_bytes(&f, 8).and_then(pb_duration_ms),
                        started_ms: pb_first_bytes(&f, 32).and_then(pb_duration_ms),
                    },
                );
            }
        }
    }

    let workspace = conn
        .query_row(
            "SELECT data FROM trajectory_metadata_blob WHERE id = 'main'",
            [],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .ok()
        .and_then(|blob| decode_workspace_meta(&blob));

    Some((gens, times, workspace))
}

fn clean_user_prompt(raw: &str) -> String {
    if let Some(start) = raw.find("<USER_REQUEST>") {
        let rest = &raw[start + "<USER_REQUEST>".len()..];
        if let Some(end) = rest.find("</USER_REQUEST>") {
            let inner = rest[..end].trim();
            if !inner.is_empty() {
                return inner.to_string();
            }
        }
    }
    raw.trim().to_string()
}

fn unquote_transcript_arg(val: &Value) -> String {
    let Some(raw) = val.as_str() else {
        return String::new();
    };
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(unquoted) = serde_json::from_str::<String>(trimmed) {
            return unquoted.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn parse_rfc3339_ms(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|dt| dt.timestamp_millis() as f64)
}

fn is_meta_progress_tool(name: &str) -> bool {
    matches!(
        name,
        "update_steps" | "update_focus" | "task_boundary" | "notify_user"
    )
}

fn friendly_tool_label(name: &str) -> String {
    let clean = name.trim();
    if clean.is_empty() {
        return String::new();
    }
    let lower = clean.to_ascii_lowercase();
    if lower.contains("run_command") || lower.contains("command_status") {
        "执行命令".into()
    } else if lower.contains("read_file") || lower.contains("view_file") {
        "读取文件".into()
    } else if lower.contains("edit_file")
        || lower.contains("replace_file")
        || lower.contains("multi_replace")
    {
        "编辑文件".into()
    } else if lower.contains("write_file") || lower.contains("write_to_file") {
        "写入文件".into()
    } else if lower.contains("grep") || lower.contains("search_web") || lower.contains("search") {
        "检索信息".into()
    } else if lower.contains("find_by_name") || lower.contains("list_dir") {
        "浏览目录".into()
    } else if lower.contains("subagent") || lower.contains("swarm") {
        "子智能体协作".into()
    } else if lower.contains("browser") {
        "浏览器操作".into()
    } else if lower.contains("mcp") {
        "调用 MCP 工具".into()
    } else {
        clean.to_string()
    }
}

fn parse_update_steps_arg(args: &Value) -> Option<Vec<(String, String)>> {
    let raw_steps = args.get("steps")?;
    let parsed_val: Value = match raw_steps {
        Value::Array(_) => raw_steps.clone(),
        Value::String(s) => {
            let v = serde_json::from_str::<Value>(s.trim()).ok()?;
            match v {
                Value::String(inner) => serde_json::from_str::<Value>(inner.trim()).ok()?,
                other => other,
            }
        }
        _ => return None,
    };
    let arr = parsed_val.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let title = item
            .get("title")
            .or_else(|| item.get("text"))
            .or_else(|| item.get("label"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if title.is_empty() {
            continue;
        }
        let raw_st = item
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("pending")
            .trim()
            .to_ascii_lowercase();
        let status = match raw_st.as_str() {
            "done" | "complete" | "completed" => "complete",
            "in_progress" | "running" | "active" => "running",
            "failed" | "error" => "failed",
            "skipped" => "skipped",
            _ => "pending",
        };
        out.push((title, status.to_string()));
    }
    (!out.is_empty()).then_some(out)
}

fn is_terminal_exec_reason(reason: i64) -> bool {
    matches!(reason, 1 | 2 | 3 | 6 | 11)
}

fn classify_tool_call(name: &str, args: &Value) -> (String, String, String) {
    let path_str = args
        .get("Path")
        .or_else(|| args.get("AbsolutePath"))
        .or_else(|| args.get("DirectoryPath"))
        .or_else(|| args.get("TargetFile"))
        .map(unquote_transcript_arg)
        .unwrap_or_default();
    let file = path_str
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();

    if name.contains("run_command") || name.contains("command_status") {
        let label = args
            .get("toolSummary")
            .or_else(|| args.get("CommandLine"))
            .map(unquote_transcript_arg)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.into());
        ("commands".into(), "命令".into(), label)
    } else if name.contains("read_file") || name.contains("view_file") || name.contains("list_dir")
    {
        (
            "reads".into(),
            "文件读取".into(),
            if file.is_empty() { name.into() } else { file },
        )
    } else if name.contains("write_file")
        || name.contains("edit_file")
        || name.contains("replace_file")
    {
        (
            "edits".into(),
            "文件修改".into(),
            if file.is_empty() { name.into() } else { file },
        )
    } else if name.contains("search") || name.contains("find_by_name") {
        let q = args
            .get("query")
            .or_else(|| args.get("Query"))
            .or_else(|| args.get("Pattern"))
            .map(unquote_transcript_arg)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.into());
        ("searches".into(), "搜索".into(), q)
    } else if name.contains("subagent") || name.contains("swarm") {
        let role = args
            .get("Role")
            .or_else(|| args.get("TypeName"))
            .map(unquote_transcript_arg)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.into());
        ("subagents".into(), "子智能体".into(), role)
    } else {
        ("other".into(), "工具调用".into(), name.into())
    }
}

fn build_context_categories_json(
    latest_gen: Option<&DecodedGen>,
    used_tokens: u64,
    max_tokens: Option<u64>,
) -> Vec<Value> {
    let pct_of = |t: u64| -> Value {
        match max_tokens {
            Some(mx) if mx > 0 => json!((((t as f64 / mx as f64) * 1000.0).round()) / 10.0),
            _ => Value::Null,
        }
    };

    let mut raw_groups: Vec<(String, String, u64, Vec<CtxChild>)> = Vec::new();
    if let Some(g) = latest_gen {
        for (idx, cat) in g.ctx_categories.iter().enumerate() {
            if cat.label == "System Prompt" {
                let skill_tokens: u64 = cat
                    .children
                    .iter()
                    .filter(|c| c.label == "skills")
                    .map(|c| c.tokens)
                    .sum();
                if skill_tokens > 0 {
                    let rem_children: Vec<CtxChild> = cat
                        .children
                        .iter()
                        .filter(|c| c.label != "skills")
                        .cloned()
                        .collect();
                    let rem = cat.tokens.saturating_sub(skill_tokens);
                    if rem > 0 {
                        raw_groups.push((
                            format!("group-{idx}"),
                            cat.label.clone(),
                            rem,
                            rem_children,
                        ));
                    }
                    raw_groups.push((
                        "skills".into(),
                        "Skills".into(),
                        skill_tokens,
                        Vec::new(),
                    ));
                    continue;
                }
            }
            raw_groups.push((
                format!("group-{idx}"),
                cat.label.clone(),
                cat.tokens,
                cat.children.clone(),
            ));
        }
    }

    let raw_sum: u64 = raw_groups.iter().map(|g| g.2).sum();
    let mut out = Vec::new();
    for (key, label, raw_toks, children) in raw_groups {
        let scaled = if raw_sum > 0 && used_tokens > 0 {
            ((raw_toks as f64 / raw_sum as f64) * used_tokens as f64).round() as u64
        } else {
            raw_toks
        };
        let child_sum: u64 = children.iter().map(|c| c.tokens).sum();
        let ch_json: Vec<Value> = children
            .into_iter()
            .map(|c| {
                let ct = if child_sum > 0 && scaled > 0 {
                    ((c.tokens as f64 / child_sum as f64) * scaled as f64).round() as u64
                } else {
                    c.tokens
                };
                json!({
                    "label": c.label,
                    "reportedTokens": c.tokens,
                    "tokens": ct,
                    "percent": pct_of(ct),
                })
            })
            .collect();
        out.push(json!({
            "key": key,
            "label": label,
            "reportedTokens": raw_toks,
            "tokens": scaled,
            "estimated": true,
            "percent": pct_of(scaled),
            "tone": "active",
            "children": ch_json,
        }));
    }

    if out.is_empty() && used_tokens > 0 {
        out.push(json!({
            "key": "input",
            "label": "输入上下文",
            "tokens": used_tokens,
            "estimated": false,
            "percent": pct_of(used_tokens),
            "tone": "active",
            "children": [],
        }));
    }
    if let Some(mx) = max_tokens {
        let free = mx.saturating_sub(used_tokens);
        out.push(json!({
            "key": "free",
            "label": "剩余空间",
            "tokens": free,
            "percent": pct_of(free),
            "tone": "free",
            "children": [],
        }));
    }
    out
}

fn resolve_compaction_context_usage(
    latest_gen: Option<&DecodedGen>,
    raw_used_tokens: u64,
    max_tokens: Option<u64>,
    last_checkpoint_step: Option<i64>,
    last_checkpoint_summary_tokens: u64,
) -> (bool, Option<f64>, u64) {
    let latest_gen_max_step = latest_gen
        .and_then(|g| g.step_indices.iter().copied().max())
        .unwrap_or(-1);
    let compacted_pending = last_checkpoint_step
        .is_some_and(|cp_step| cp_step >= 0 && cp_step >= latest_gen_max_step);
    if !compacted_pending {
        return (false, None, raw_used_tokens);
    }
    let pre_compact_percent = max_tokens.map(|mx| {
        if mx > 0 {
            (((raw_used_tokens as f64 / mx as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    });
    let fixed_overhead: u64 = latest_gen
        .map(|g| {
            g.ctx_categories
                .iter()
                .filter(|c| {
                    let l = c.label.to_ascii_lowercase();
                    l.contains("system")
                        || l.contains("tool")
                        || l.contains("skill")
                        || l.contains("rule")
                        || l.contains("instruction")
                })
                .map(|c| c.tokens)
                .sum::<u64>()
        })
        .filter(|&v| v > 0)
        .unwrap_or(14_000);
    let summary_toks = if last_checkpoint_summary_tokens > 0 {
        last_checkpoint_summary_tokens
    } else {
        latest_gen.map(|g| g.output_tokens).unwrap_or(3_500)
    };
    let est = fixed_overhead.saturating_add(summary_toks);
    let cap = max_tokens.unwrap_or(raw_used_tokens.max(est));
    let used_tokens = if raw_used_tokens > 0 {
        est.min(cap).min(raw_used_tokens)
    } else {
        est.min(cap)
    };
    (true, pre_compact_percent, used_tokens)
}

/// 构造 100% 兼容原版 `native-ui.js` / `native-panels.js` 的 `state` RPC 响应。
pub fn build_powertools_session_state(
    requested_conv_id: Option<&str>,
    execution_hint: Option<&Value>,
    settings_obj: &Value,
    fx_rates: &Value,
) -> Value {
    let Some(app_dir) = app_data_dir() else {
        return empty_session_state(settings_obj, fx_rates);
    };

    let conv_id = requested_conv_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| find_most_recent_conversation_db(&app_dir).map(|(id, _)| id))
        .unwrap_or_default();

    if conv_id.is_empty() {
        return empty_session_state(settings_obj, fx_rates);
    }

    let db_path = app_dir
        .join("conversations")
        .join(format!("{conv_id}.db"));
    let transcript_path = app_dir
        .join("brain")
        .join(&conv_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");

    let (gens, times, workspace) = read_db_full(&db_path).unwrap_or_default();

    let steps: Vec<Value> = fs::read_to_string(&transcript_path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .collect()
        })
        .unwrap_or_default();

    // 按 USER_INPUT 切分轮次 (turns)
    struct TurnAcc {
        turn_number: usize,
        step_start: i64,
        step_end: i64,
        user_message: String,
        started_ms: Option<f64>,
        completed_ms: Option<f64>,
        status: String,
        tool_calls: Vec<Value>,
        model: String,
    }
    let mut turns_acc: Vec<TurnAcc> = Vec::new();
    let mut errors_json: Vec<Value> = Vec::new();
    let mut step_to_turn: HashMap<i64, usize> = HashMap::new();
    let mut checkpoint_steps: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut last_checkpoint_step: Option<i64> = None;
    let mut last_checkpoint_summary_tokens: u64 = 0;
    let mut latest_tasks: Vec<(String, String)> = Vec::new();
    let mut latest_tasks_turn_idx: Option<usize> = None;
    let mut latest_focus_text: String = String::new();
    let mut latest_focus_turn_idx: Option<usize> = None;
    let mut last_turn_ended_error = false;

    for step in &steps {
        let stype = step.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let sidx = step
            .get("step_index")
            .and_then(|v| v.as_i64())
            .unwrap_or(-1);
        let tinfo = times.get(&sidx);
        let created = tinfo
            .and_then(|t| t.created_ms)
            .or_else(|| step.get("created_at").and_then(|v| v.as_str()).and_then(parse_rfc3339_ms));
        let finished = tinfo.and_then(|t| t.completed_ms.or(t.finished_ms)).or(created);

        let is_checkpoint = stype.eq_ignore_ascii_case("CHECKPOINT")
            || stype.eq_ignore_ascii_case("COMPACTION")
            || step
                .get("content")
                .and_then(|v| v.as_str())
                .is_some_and(|c| c.starts_with("# Resuming from a compaction"));
        if is_checkpoint && sidx >= 0 {
            checkpoint_steps.insert(sidx);
            if last_checkpoint_step.map(|p| sidx >= p).unwrap_or(true) {
                last_checkpoint_step = Some(sidx);
                let out_tok = step
                    .get("output_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let est_from_len = step
                    .get("content")
                    .and_then(|v| v.as_str())
                    .map(|c| (c.len() as u64 / 3).max(500))
                    .unwrap_or(0);
                last_checkpoint_summary_tokens = if out_tok > 0 { out_tok } else { est_from_len };
            }
        }

        if stype == "USER_INPUT" {
            let content = step.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let cleaned = clean_user_prompt(content);
            let turn_no = turns_acc.len() + 1;
            last_turn_ended_error = false;
            turns_acc.push(TurnAcc {
                turn_number: turn_no,
                step_start: sidx,
                step_end: sidx,
                user_message: cleaned,
                started_ms: created,
                completed_ms: finished,
                status: "complete".into(),
                tool_calls: Vec::new(),
                model: String::new(),
            });
        }
        if let Some(cur) = turns_acc.last_mut() {
            let cur_turn_idx = cur.turn_number - 1;
            if sidx > cur.step_end {
                cur.step_end = sidx;
            }
            if let Some(end) = finished {
                if cur.completed_ms.map(|p| end > p).unwrap_or(true) {
                    cur.completed_ms = Some(end);
                }
            }
            step_to_turn.insert(sidx, cur_turn_idx);

            if stype == "PLANNER_RESPONSE" {
                last_turn_ended_error = false;
                if let Some(calls) = step.get("tool_calls").and_then(|v| v.as_array()) {
                    let step_dur = match (created, tinfo.and_then(|t| t.completed_ms.or(t.finished_ms))) {
                        (Some(a), Some(b)) if b > a => Some(b - a),
                        _ => None,
                    };
                    for call in calls {
                        let name = call.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                        let args = call.get("args").unwrap_or(&Value::Null);
                        if name == "update_steps" {
                            if let Some(parsed_tasks) = parse_update_steps_arg(args) {
                                latest_tasks = parsed_tasks;
                                latest_tasks_turn_idx = Some(cur_turn_idx);
                            }
                        } else if name == "update_focus" {
                            if let Some(focus_val) = args.get("focus") {
                                let focus = unquote_transcript_arg(focus_val);
                                if !focus.is_empty() {
                                    latest_focus_text = focus;
                                    latest_focus_turn_idx = Some(cur_turn_idx);
                                }
                            }
                        }
                        let (gk, gl, il) = classify_tool_call(name, args);
                        cur.tool_calls.push(json!({
                            "stepIndex": sidx,
                            "groupKey": gk,
                            "groupLabel": gl,
                            "itemLabel": il,
                            "toolName": name,
                            "detailTitle": il,
                            "durationMs": step_dur,
                        }));
                    }
                }
            }
        }
        if stype == "ERROR_MESSAGE" {
            last_turn_ended_error = true;
            errors_json.push(json!({
                "id": format!("step-{sidx}"),
                "timestampMs": created,
                "message": step.get("content").and_then(|v| v.as_str()).unwrap_or(""),
                "stepIndex": sidx,
            }));
        }
    }

    // 汇总 requests + 归属 turn + 速度/TTFT/费用统计
    let mut requests_json: Vec<Value> = Vec::new();
    let mut turn_gens: HashMap<usize, Vec<&DecodedGen>> = HashMap::new();
    let mut total_input: u64 = 0;
    let mut total_cache: u64 = 0;
    let mut total_output: u64 = 0;
    let mut total_thinking: u64 = 0;
    let mut total_cost_usd: f64 = 0.0;
    let mut model_time_ms: f64 = 0.0;
    let mut gen_time_ms: f64 = 0.0;
    let mut timed_output: u64 = 0;
    let mut ttfts: Vec<f64> = Vec::new();
    let mut speeds: Vec<f64> = Vec::new();
    let mut latest_model = String::new();

    for g in &gens {
        if !g.model_name.is_empty() {
            latest_model = g.model_name.clone();
        }
        let owner = g
            .step_indices
            .iter()
            .find_map(|si| step_to_turn.get(si).copied())
            .or_else(|| turns_acc.len().checked_sub(1));
        if let Some(ti) = owner {
            turn_gens.entry(ti).or_default().push(g);
            if !g.model_name.is_empty() {
                turns_acc[ti].model = g.model_name.clone();
            }
        }

        total_input += g.input_tokens;
        total_cache += g.cache_read_tokens;
        total_output += g.output_tokens;
        total_thinking += g.thinking_tokens;

        let ttft = g.ttft_ms.unwrap_or(0.0);
        let stream_ms = g.streaming_ms.unwrap_or(0.0);
        if ttft > 0.0 || stream_ms > 0.0 {
            model_time_ms += ttft + stream_ms;
        }
        let mut tps: Option<f64> = None;
        if g.output_tokens > 0 && stream_ms >= 50.0 {
            let v = (g.output_tokens as f64) * 1000.0 / stream_ms;
            if v.is_finite() && v > 0.1 && v < 5000.0 {
                let r = (v * 10.0).round() / 10.0;
                tps = Some(r);
                speeds.push(r);
                gen_time_ms += stream_ms;
                timed_output += g.output_tokens;
            }
        }
        if let Some(t) = g.ttft_ms.filter(|&x| x > 0.0) {
            ttfts.push(t);
        }

        let step_idx = g.step_indices.first().copied().unwrap_or(g.idx);
        let ts_ms = times
            .get(&step_idx)
            .and_then(|t| t.created_ms.or(t.started_ms))
            .unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as f64)
                    .unwrap_or(0.0)
            });

        let cost = estimate_request_cost_usd(
            &g.model_name,
            g.input_tokens,
            g.cache_read_tokens,
            g.output_tokens,
        );
        total_cost_usd += cost;

        let is_compaction_gen = g.step_indices.iter().any(|si| checkpoint_steps.contains(si));

        if g.input_tokens > 0
            || g.cache_read_tokens > 0
            || g.output_tokens > 0
            || !g.error.is_empty()
        {
            requests_json.push(json!({
                "id": format!("gen-{}", g.idx),
                "conversationId": conv_id,
                "stepIndex": step_idx,
                "kind": if is_compaction_gen { json!("compaction") } else { Value::Null },
                "status": if g.error.is_empty() { "success" } else { "error" },
                "timestampMs": ts_ms,
                "model": if g.model_name.is_empty() { latest_model.clone() } else { g.model_name.clone() },
                "inputTokens": g.input_tokens,
                "cacheReadTokens": g.cache_read_tokens,
                "outputTokens": g.output_tokens,
                "thinkingTokens": g.thinking_tokens,
                "responseTokens": g.response_tokens,
                "ttftMs": g.ttft_ms,
                "streamingMs": g.streaming_ms,
                "durationMs": if ttft + stream_ms > 0.0 { Some(ttft + stream_ms) } else { None },
                "tps": tps,
                "tpsMode": "stream",
                "tpsDurationMs": g.streaming_ms,
                "costUsd": cost,
                "error": if g.error.is_empty() { Value::Null } else { json!(g.error) },
            }));
        }
    }

    // 解析前端 executionState 运行态（兼容原生枚举 status=2/3/4 + notFullyIdle + activeSubagents + live）
    let exec_status = execution_hint.and_then(|e| e.get("status").and_then(|v| v.as_i64()));
    let exec_term = execution_hint
        .and_then(|e| e.get("terminationReason").and_then(|v| v.as_i64()));
    let exec_not_idle = execution_hint
        .and_then(|e| e.get("notFullyIdle").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let exec_real_subagents: Vec<String> = execution_hint
        .and_then(|e| e.get("activeSubagents").and_then(|v| v.as_array()))
        .map(|arr| {
            arr.iter()
                .filter(|s| !s.get("isSideQuestion").and_then(|v| v.as_bool()).unwrap_or(false))
                .map(|s| {
                    s.get("title")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .unwrap_or("")
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default();
    let exec_canceling = exec_status == Some(4);
    let exec_running = exec_canceling
        || exec_status == Some(2)
        || exec_status == Some(3)
        || (exec_status == Some(1)
            && !exec_term.is_some_and(is_terminal_exec_reason)
            && (exec_not_idle || !exec_real_subagents.is_empty()))
        || execution_hint
            .and_then(|e| e.get("running").and_then(|v| v.as_bool()))
            .unwrap_or(false);

    // 构造 turns JSON
    let turns_len = turns_acc.len();
    let mut turns_json = Vec::with_capacity(turns_len);
    for (idx, mut t) in turns_acc.into_iter().enumerate() {
        if idx + 1 == turns_len && exec_running {
            t.status = "running".into();
        }
        let tg = turn_gens.get(&idx).cloned().unwrap_or_default();
        let mut t_in = 0u64;
        let mut t_cache = 0u64;
        let mut t_out = 0u64;
        let mut t_think = 0u64;
        let mut s_out = 0u64;
        let mut s_ms = 0.0f64;
        for g in &tg {
            t_in += g.input_tokens;
            t_cache += g.cache_read_tokens;
            t_out += g.output_tokens;
            t_think += g.thinking_tokens;
            if g.output_tokens > 0 {
                if let Some(ms) = g.streaming_ms.filter(|&m| m >= 50.0) {
                    s_out += g.output_tokens;
                    s_ms += ms;
                }
            }
        }
        let t_total_in = t_in + t_cache;
        let t_cache_pct = if t_total_in > 0 {
            Some(((t_cache as f64 / t_total_in as f64) * 1000.0).round() / 10.0)
        } else {
            None
        };
        let t_tps = if s_ms > 0.0 && s_out > 0 {
            Some(((s_out as f64 * 1000.0 / s_ms) * 10.0).round() / 10.0)
        } else {
            None
        };
        let worked_ms = match (t.started_ms, t.completed_ms) {
            (Some(a), Some(b)) if b >= a => Some(b - a),
            _ => None,
        };

        // 归类 toolGroups
        let mut group_order: Vec<String> = Vec::new();
        let mut group_map: HashMap<String, (String, Vec<Value>)> = HashMap::new();
        for tc in &t.tool_calls {
            let gk = tc["groupKey"].as_str().unwrap_or("other").to_string();
            let gl = tc["groupLabel"].as_str().unwrap_or("工具调用").to_string();
            if !group_map.contains_key(&gk) {
                group_order.push(gk.clone());
                group_map.insert(gk.clone(), (gl, Vec::new()));
            }
            if let Some(entry) = group_map.get_mut(&gk) {
                entry.1.push(tc.clone());
            }
        }
        let tool_groups: Vec<Value> = group_order
            .into_iter()
            .filter_map(|gk| {
                let (gl, items) = group_map.remove(&gk)?;
                Some(json!({ "groupKey": gk, "groupLabel": gl, "items": items }))
            })
            .collect();

        turns_json.push(json!({
            "turnNumber": t.turn_number,
            "stepIndexStart": t.step_start,
            "stepIndexEnd": t.step_end,
            "userMessage": t.user_message,
            "model": if t.model.is_empty() { latest_model.clone() } else { t.model },
            "status": t.status,
            "startedAtMs": t.started_ms,
            "completedAtMs": t.completed_ms,
            "workedDurationMs": worked_ms,
            "durationMs": worked_ms,
            "toolCalls": t.tool_calls,
            "toolGroups": tool_groups,
            "totalInputTokens": t_total_in,
            "inputTokens": t_in,
            "cacheReadTokens": t_cache,
            "outputTokens": t_out,
            "thinkingTokens": t_think,
            "cacheHitPercent": t_cache_pct,
            "requestCount": tg.len(),
            "tps": t_tps,
        }));
    }

    // 计算最新上下文快照与分类饼图（压缩完成后不等下一轮即可即时回落为估算值）
    let latest_gen = gens
        .iter()
        .rev()
        .find(|g| (g.input_tokens + g.cache_read_tokens) > 0 || g.ctx_used_tokens.is_some());
    let raw_used_tokens = latest_gen
        .map(|g| {
            let p = g.input_tokens + g.cache_read_tokens;
            if p > 0 { p } else { g.ctx_used_tokens.unwrap_or(0) }
        })
        .unwrap_or(0);
    let reported_max = latest_gen.and_then(|g| g.ctx_max_tokens);
    let max_tokens = reported_max
        .filter(|&m| m >= raw_used_tokens && m >= 8_192)
        .or_else(|| {
            if raw_used_tokens > 0 {
                Some(estimate_model_context_window(&latest_model).max(raw_used_tokens))
            } else {
                None
            }
        });

    let compactions_count = checkpoint_steps.len();
    let (compacted_pending, pre_compact_percent, used_tokens) = resolve_compaction_context_usage(
        latest_gen,
        raw_used_tokens,
        max_tokens,
        last_checkpoint_step,
        last_checkpoint_summary_tokens,
    );

    let used_percent = max_tokens.map(|mx| {
        if mx > 0 {
            (((used_tokens as f64 / mx as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    });
    let free_percent = used_percent.map(|p| ((100.0 - p) * 10.0).round() / 10.0);
    let categories = if compacted_pending {
        let pct_of = |t: u64| -> Option<f64> {
            max_tokens.map(|mx| {
                if mx > 0 {
                    (((t as f64 / mx as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
                } else {
                    0.0
                }
            })
        };
        let mut cats = vec![json!({
            "key": "compacted-summary",
            "label": "压缩后上下文（估）",
            "tokens": used_tokens,
            "estimated": true,
            "percent": pct_of(used_tokens),
            "tone": "active",
            "children": [],
        })];
        if let Some(mx) = max_tokens {
            let free = mx.saturating_sub(used_tokens);
            cats.push(json!({
                "key": "free",
                "label": "剩余空间",
                "tokens": free,
                "percent": pct_of(free),
                "tone": "free",
                "children": [],
            }));
        }
        cats
    } else {
        build_context_categories_json(latest_gen, used_tokens, max_tokens)
    };

    let total_in_cache = total_input + total_cache;
    let cache_hit_pct = if total_in_cache > 0 {
        Some(((total_cache as f64 / total_in_cache as f64) * 1000.0).round() / 10.0)
    } else {
        None
    };
    let avg_tps = if gen_time_ms > 0.0 && timed_output > 0 {
        Some(((timed_output as f64 * 1000.0 / gen_time_ms) * 10.0).round() / 10.0)
    } else {
        speeds.last().copied()
    };
    let peak_tps = speeds
        .iter()
        .copied()
        .fold(None::<f64>, |acc, x| Some(acc.map(|a| a.max(x)).unwrap_or(x)));
    let latest_ttft = ttfts.last().copied().map(f64::round);
    let median_ttft = if ttfts.is_empty() {
        None
    } else {
        ttfts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Some(ttfts[ttfts.len() / 2].round())
    };
    let tool_count: usize = turns_json
        .iter()
        .filter_map(|t| t["toolCalls"].as_array().map(|a| a.len()))
        .sum();

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0);
    let progress_json = build_progress_payload(
        execution_hint,
        exec_status,
        exec_term,
        exec_not_idle,
        &exec_real_subagents,
        exec_canceling,
        exec_running,
        &turns_json,
        &latest_tasks,
        latest_tasks_turn_idx,
        &latest_focus_text,
        latest_focus_turn_idx,
        last_turn_ended_error,
        now_ms,
    );

    json!({
        "conversationId": conv_id,
        "sessions": [],
        "modelName": if latest_model.is_empty() { "未知模型".to_string() } else { latest_model.clone() },
        "workspace": workspace,
        "hookEventsCount": 0,
        "contextWindow": {
            "usedTokens": used_tokens,
            "maxTokens": max_tokens,
            "reportedMaxTokens": reported_max,
            "estimatedUsedTokens": latest_gen.and_then(|g| g.ctx_used_tokens),
            "usedPercent": used_percent,
            "freePercent": free_percent,
            "categories": categories,
            "compactedPending": compacted_pending,
            "preCompactPercent": pre_compact_percent,
            "compactions": compactions_count,
            "source": if compacted_pending {
                "compaction-estimate"
            } else if latest_gen.map(|g| g.input_tokens + g.cache_read_tokens > 0).unwrap_or(false) {
                "provider-usage"
            } else {
                "client-estimate"
            },
            "inputTokens": latest_gen.map(|g| g.input_tokens).unwrap_or(0),
            "cacheReadTokens": latest_gen.map(|g| g.cache_read_tokens).unwrap_or(0),
            "outputTokens": latest_gen.map(|g| g.output_tokens).unwrap_or(0),
        },
        "telemetry": {
            "turnCount": turns_json.len(),
            "stepCount": steps.len(),
            "modelTimeMs": if model_time_ms > 0.0 { Some(model_time_ms.round()) } else { None },
            "toolTimeMs": Value::Null,
            "ttftMs": latest_ttft,
            "medianTtftMs": median_ttft,
            "tps": avg_tps,
            "peakTps": peak_tps,
            "latestTps": speeds.last().copied(),
            "requestCount": requests_json.len(),
            "errorCount": errors_json.len(),
            "thinkingTokens": total_thinking,
            "toolCount": tool_count,
            "timedOutputTokens": timed_output,
            "generationTimeMs": if gen_time_ms > 0.0 { Some(gen_time_ms.round()) } else { None },
            "totalTokens": total_in_cache + total_output,
            "inputTokens": total_input,
            "cacheReadTokens": total_cache,
            "outputTokens": total_output,
            "cacheHitPercent": cache_hit_pct,
        },
        "cost": {
            "totalUsd": (total_cost_usd * 10_000.0).round() / 10_000.0,
            "pricedRequests": requests_json.len(),
            "unpricedRequests": 0,
        },
        "turns": turns_json,
        "requests": requests_json,
        "errors": errors_json,
        "progress": progress_json,
        "settings": settings_obj,
        "fxRate": fx_rates.get("CNY").and_then(|v| v.as_f64()).unwrap_or(7.2),
        "fxRates": fx_rates,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_progress_payload(
    execution_hint: Option<&Value>,
    exec_status: Option<i64>,
    exec_term: Option<i64>,
    exec_not_idle: bool,
    exec_real_subagents: &[String],
    exec_canceling: bool,
    exec_running: bool,
    turns_json: &[Value],
    latest_tasks: &[(String, String)],
    latest_tasks_turn_idx: Option<usize>,
    latest_focus_text: &str,
    latest_focus_turn_idx: Option<usize>,
    last_turn_ended_error: bool,
    now_ms: f64,
) -> Value {
    let live = execution_hint.and_then(|e| e.get("live"));
    let live_waiting = live
        .and_then(|l| l.get("waiting").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let live_case = live
        .and_then(|l| l.get("lastCase").and_then(|v| v.as_str()))
        .unwrap_or("");
    let live_has_thinking = live
        .and_then(|l| l.get("hasThinking").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let live_has_response = live
        .and_then(|l| l.get("hasResponse").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let live_tool_count = live
        .and_then(|l| l.get("toolCallCount").and_then(|v| v.as_u64()))
        .unwrap_or(0);
    let live_tool_name = live
        .and_then(|l| l.get("toolName").and_then(|v| v.as_str()))
        .map(str::trim)
        .unwrap_or("");
    let live_error = live
        .and_then(|l| l.get("errorText").and_then(|v| v.as_str()))
        .map(str::trim)
        .unwrap_or("");
    let live_gen_error = live
        .and_then(|l| l.get("genError").and_then(|v| v.as_str()))
        .map(str::trim)
        .unwrap_or("");
    let live_activity_ms = live.and_then(|l| l.get("lastActivityAtMs").and_then(|v| v.as_f64()));

    let status = if exec_canceling {
        "canceling"
    } else if exec_running {
        "running"
    } else if exec_term == Some(2) {
        "stopped"
    } else if exec_term == Some(6) || !live_error.is_empty() || last_turn_ended_error {
        "error"
    } else if !turns_json.is_empty() || !latest_tasks.is_empty() {
        "complete"
    } else {
        "idle"
    };

    let (phase, phase_detail, retry_count, retry_error) = if status == "running" {
        if live_waiting {
            ("waiting", friendly_tool_label(live_tool_name), 0usize, "")
        } else if !exec_real_subagents.is_empty() {
            let detail = exec_real_subagents
                .iter()
                .find(|s| !s.is_empty())
                .cloned()
                .unwrap_or_default();
            ("subagent", detail, 0, "")
        } else if exec_status == Some(1) && exec_not_idle {
            ("background", String::new(), 0, "")
        } else if !live_gen_error.is_empty() {
            ("retrying", String::new(), 1, live_gen_error)
        } else if !live_tool_name.is_empty()
            && !is_meta_progress_tool(live_tool_name)
            && (live_case != "plannerResponse" || live_tool_count > 0)
        {
            ("tool", friendly_tool_label(live_tool_name), 0, "")
        } else if live_has_response && (live_case.is_empty() || live_case == "plannerResponse") {
            ("streaming", String::new(), 0, "")
        } else if live_has_thinking {
            ("thinking", "thinking".to_string(), 0, "")
        } else {
            ("thinking", "waiting-model".to_string(), 0, "")
        }
    } else if status == "canceling" {
        ("tool", String::new(), 0, "")
    } else {
        ("idle", String::new(), 0, "")
    };

    let turns_len = turns_json.len();
    let tasks_all_complete = !latest_tasks.is_empty()
        && latest_tasks
            .iter()
            .all(|(_, st)| st == "complete" || st == "skipped");
    let stale = match latest_tasks_turn_idx {
        Some(ti) if turns_len > 0 && ti + 1 < turns_len && tasks_all_complete => true,
        _ => false,
    };
    let tasks_json: Vec<Value> = if stale {
        Vec::new()
    } else {
        latest_tasks
            .iter()
            .map(|(title, st)| json!({ "title": title, "status": st }))
            .collect()
    };

    let last_turn = turns_json.last();
    let raw_tool_calls = last_turn
        .and_then(|t| t.get("toolCalls").and_then(|v| v.as_array()))
        .cloned()
        .unwrap_or_default();
    let real_calls: Vec<&Value> = raw_tool_calls
        .iter()
        .filter(|tc| {
            let tn = tc.get("toolName").and_then(|v| v.as_str()).unwrap_or("");
            !is_meta_progress_tool(tn)
        })
        .collect();
    let mut tool_count = real_calls.len();
    let mut recent_activity: Vec<Value> = real_calls
        .iter()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .enumerate()
        .map(|(i, tc)| {
            let step_idx = tc.get("stepIndex").and_then(|v| v.as_i64()).unwrap_or(i as i64);
            let tool_name = tc.get("toolName").and_then(|v| v.as_str()).unwrap_or("tool");
            let group_key = tc.get("groupKey").and_then(|v| v.as_str()).unwrap_or("other");
            let item_label = tc
                .get("itemLabel")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(tool_name);
            let group_label = tc
                .get("groupLabel")
                .and_then(|v| v.as_str())
                .unwrap_or("工具调用");
            let label = if item_label == tool_name {
                friendly_tool_label(tool_name)
            } else {
                format!("{group_label}：{item_label}")
            };
            json!({
                "id": format!("tc-{step_idx}-{i}"),
                "label": label,
                "detail": item_label,
                "groupKey": group_key,
                "status": "complete",
                "durationMs": tc.get("durationMs").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();

    if status == "running" && phase == "tool" && !live_tool_name.is_empty() {
        let (gk, _, _) = classify_tool_call(live_tool_name, &Value::Null);
        let live_label = friendly_tool_label(live_tool_name);
        recent_activity.push(json!({
            "id": "live-tool",
            "label": live_label,
            "detail": live_tool_name,
            "groupKey": gk,
            "status": "running",
            "durationMs": Value::Null,
        }));
        if recent_activity.len() > 8 {
            recent_activity.remove(0);
        }
        tool_count = tool_count.max(recent_activity.len());
    }

    let started_at_ms = last_turn
        .and_then(|t| t.get("startedAtMs").and_then(|v| v.as_f64()))
        .or_else(|| if exec_running { live_activity_ms } else { None });
    let completed_at_ms = last_turn.and_then(|t| t.get("completedAtMs").and_then(|v| v.as_f64()));
    let elapsed_ms = match (exec_running, started_at_ms, completed_at_ms) {
        (true, Some(s), _) if now_ms >= s => Some((now_ms - s).round()),
        (false, Some(s), Some(e)) if e >= s => Some((e - s).round()),
        _ => None,
    };
    let phase_started_at_ms = if exec_running {
        live_activity_ms.or(started_at_ms)
    } else {
        None
    };
    let phase_elapsed_ms = phase_started_at_ms
        .filter(|&s| now_ms >= s)
        .map(|s| (now_ms - s).round());
    let silent_since_ms = if status == "running" && (phase == "thinking" || phase == "streaming") {
        live_activity_ms
    } else {
        None
    };
    let silent_ms = silent_since_ms
        .filter(|&s| now_ms >= s)
        .map(|s| (now_ms - s).round());

    let focus_is_current = latest_focus_turn_idx
        .is_some_and(|ti| turns_len == 0 || ti + 1 >= turns_len);
    let current_text = if status == "running" && focus_is_current && !latest_focus_text.is_empty() {
        Some(latest_focus_text.to_string())
    } else {
        None
    };

    json!({
        "status": status,
        "phase": phase,
        "phaseDetail": phase_detail,
        "activeSubagentCount": exec_real_subagents.len(),
        "retryCount": retry_count,
        "retryError": if retry_error.is_empty() { Value::Null } else { json!(retry_error) },
        "current": current_text,
        "title": current_text,
        "stale": stale,
        "tasks": tasks_json,
        "toolCount": tool_count,
        "recentActivity": recent_activity,
        "startedAtMs": started_at_ms,
        "elapsedMs": elapsed_ms,
        "phaseStartedAtMs": phase_started_at_ms,
        "phaseElapsedMs": phase_elapsed_ms,
        "silentSinceMs": silent_since_ms,
        "silentMs": silent_ms,
        "turnNumber": turns_len,
    })
}

fn empty_session_state(settings_obj: &Value, fx_rates: &Value) -> Value {
    json!({
        "conversationId": "",
        "sessions": [],
        "modelName": "未知模型",
        "workspace": Value::Null,
        "hookEventsCount": 0,
        "contextWindow": {
            "usedTokens": 0,
            "maxTokens": Value::Null,
            "usedPercent": Value::Null,
            "freePercent": Value::Null,
            "categories": [],
            "source": "transcript",
            "inputTokens": 0,
            "cacheReadTokens": 0,
            "outputTokens": 0,
        },
        "telemetry": {
            "turnCount": 0,
            "stepCount": 0,
            "tps": Value::Null,
            "peakTps": Value::Null,
            "latestTps": Value::Null,
            "requestCount": 0,
            "errorCount": 0,
            "thinkingTokens": 0,
            "toolCount": 0,
            "totalTokens": 0,
            "inputTokens": 0,
            "cacheReadTokens": 0,
            "outputTokens": 0,
            "cacheHitPercent": Value::Null,
        },
        "cost": { "totalUsd": 0.0, "pricedRequests": 0, "unpricedRequests": 0 },
        "turns": [],
        "requests": [],
        "errors": [],
        "progress": {
            "status": "idle",
            "phase": "idle",
            "phaseDetail": "",
            "activeSubagentCount": 0,
            "retryCount": 0,
            "retryError": Value::Null,
            "current": Value::Null,
            "title": Value::Null,
            "stale": false,
            "tasks": [],
            "toolCount": 0,
            "recentActivity": [],
            "startedAtMs": Value::Null,
            "elapsedMs": Value::Null,
            "phaseStartedAtMs": Value::Null,
            "phaseElapsedMs": Value::Null,
            "silentSinceMs": Value::Null,
            "silentMs": Value::Null,
            "turnNumber": 0,
        },
        "settings": settings_obj,
        "fxRate": fx_rates.get("CNY").and_then(|v| v.as_f64()).unwrap_or(7.2),
        "fxRates": fx_rates,
    })
}

/// 仪表盘账号归属上下文（由 `agy-route` 宿主从当前活跃账号 + `switch_events` 切号历史构造）。
#[derive(Clone, Debug, Default)]
pub struct DashboardAttributionContext {
    pub active_email: String,
    pub known_emails: Vec<String>,
    /// 按 `created_at` 升序排列的成功 IDE 切号时间线：`(unix_secs, lowercase_email)`
    pub switch_timeline: Vec<(i64, String)>,
    /// 请求归属持久化缓存路径（`<data_dir>/powertools-data/request-accounts.json`）
    pub cache_path: Option<PathBuf>,
}

/// 内置主流模型每百万 Token 公开参考单价（USD，2026-12-01 正式标准价），与 `lookup_model_unit_rates` 严格一致。
pub fn default_pricing_rates_json() -> Value {
    const MODELS: &[(&str, Option<f64>, Option<&str>)] = &[
        ("gemini-4-carbon", None, None),
        ("gemini-4-argon", None, None),
        ("gemini-4-neon", None, None),
        ("gemini-4-hydrogen", None, None),
        ("gemini-3.1-pro", None, None),
        ("gemini-3.8-flash", None, None),
        ("gemini-3.7-flash", None, None),
        ("gemini-3.6-flash", None, None),
        ("gemini-3.5-flash", None, None),
        ("claude-opus-5-5", Some(6.25), Some("5m")),
        ("claude-opus-4-6", Some(6.25), Some("5m")),
        ("claude-sonnet-4-6", Some(3.75), Some("5m")),
        ("gpt-oss-120b", None, None),
    ];
    let rows: Vec<Value> = MODELS
        .iter()
        .map(|(model, cache_write, ttl)| {
            let (input, cache, output) = lookup_model_unit_rates(model);
            let mut obj = json!({
                "model": model,
                "input": input,
                "output": output,
                "cache": cache,
                "cacheWrite": cache_write,
            });
            if let Some(t) = ttl {
                obj["cacheWriteTtl"] = json!(t);
            }
            obj
        })
        .collect();
    Value::Array(rows)
}

/// 按请求时间戳 + 持久化缓存 + 切号时间线 + 当前活跃账号解析单条请求的归属邮箱。
fn resolve_request_account_email(
    req_id: &str,
    ts_ms: f64,
    now_secs: i64,
    ctx: &DashboardAttributionContext,
    cache: &HashMap<String, String>,
) -> String {
    if let Some(cached) = cache.get(req_id).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return cached.to_ascii_lowercase();
    }
    let active = ctx.active_email.trim().to_ascii_lowercase();
    let ts_sec = if ts_ms.is_finite() && ts_ms > 0.0 {
        (ts_ms / 1000.0).floor() as i64
    } else {
        0
    };

    // 若存在切号时间线，按时间定位当时生效的 IDE 账号（允许 5 秒时钟/写入偏移）
    if !ctx.switch_timeline.is_empty() && ts_sec > 0 {
        let mut matched: Option<&str> = None;
        for (ev_ts, ev_email) in &ctx.switch_timeline {
            if *ev_ts <= ts_sec + 5 {
                let clean = ev_email.trim();
                if !clean.is_empty() {
                    matched = Some(clean);
                }
            } else {
                break;
            }
        }
        if let Some(email) = matched {
            // 若该请求刚发生（近 5 分钟内）且处于时间线末尾之后，而用户在外部切了号导致 active 与最后一次记录不一致，以实测 active 为准
            let last_ev_ts = ctx.switch_timeline.last().map(|(t, _)| *t).unwrap_or(0);
            if !active.is_empty()
                && ts_sec >= last_ev_ts
                && now_secs.saturating_sub(ts_sec) <= 300
                && !email.eq_ignore_ascii_case(&active)
            {
                return active;
            }
            return email.to_ascii_lowercase();
        }
        // 请求早于第一条切号记录：若当前只存在单账号（或无历史其他账号切换），归属当前账号；否则保留为空（显示在「历史未归属」中避免误归）
        if !active.is_empty() && ctx.known_emails.len() <= 1 {
            return active;
        }
        return String::new();
    }

    // 从未通过 agy-route 切过号时，全部本地请求归属当前活跃账号
    active
}

fn load_request_account_cache(path: &Path) -> HashMap<String, String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<HashMap<String, String>>(&raw).ok())
        .unwrap_or_default()
}

fn save_request_account_cache(path: &Path, cache: &HashMap<String, String>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if let Ok(text) = serde_json::to_string(cache) {
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, path).or_else(|_| {
                let _ = fs::remove_file(path);
                fs::rename(&tmp, path)
            });
        }
        let _ = fs::remove_file(&tmp);
    }
}

/// 扫描本地最近会话汇总全量请求，喂给「总览统计面板（Overview Dashboard）」。
pub fn build_powertools_dashboard(settings_obj: &Value, fx_rates: &Value) -> Value {
    build_powertools_dashboard_with_context(
        settings_obj,
        fx_rates,
        &DashboardAttributionContext::default(),
    )
}

/// 带账号归属上下文的仪表盘统计汇总（修复单账号筛选、成功/错误计数、模型健康时间线与价格表）。
pub fn build_powertools_dashboard_with_context(
    settings_obj: &Value,
    fx_rates: &Value,
    ctx: &DashboardAttributionContext,
) -> Value {
    let mut all_requests: Vec<Value> = Vec::new();
    let mut all_errors: Vec<Value> = Vec::new();
    let mut session_count = 0usize;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mut account_cache: HashMap<String, String> = ctx
        .cache_path
        .as_deref()
        .map(load_request_account_cache)
        .unwrap_or_default();
    let mut cache_dirty = false;
    let mut seen_emails: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut account_emails: Vec<String> = Vec::new();
    let mut push_email = |raw: &str| {
        let norm = raw.trim().to_ascii_lowercase();
        if !norm.is_empty() && seen_emails.insert(norm.clone()) {
            account_emails.push(norm);
        }
    };
    push_email(&ctx.active_email);
    for e in &ctx.known_emails {
        push_email(e);
    }
    for (_, e) in &ctx.switch_timeline {
        push_email(e);
    }

    if let Some(app_dir) = app_data_dir() {
        let conv_dir = app_dir.join("conversations");
        if let Ok(entries) = fs::read_dir(&conv_dir) {
            let mut dbs: Vec<(u128, String, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("db"))
                        .unwrap_or(false)
                    {
                        return None;
                    }
                    let id = p.file_stem()?.to_str()?.to_string();
                    let wal = PathBuf::from(format!("{}-wal", p.display()));
                    let ts = file_mtime_millis(&p).max(file_mtime_millis(&wal));
                    Some((ts, id, p))
                })
                .collect();
            dbs.sort_by(|a, b| b.0.cmp(&a.0));
            dbs.truncate(80);

            for (mtime, conv_id, db_path) in dbs {
                let Some((gens, times, workspace)) = read_db_full(&db_path) else {
                    continue;
                };
                if gens.is_empty() {
                    continue;
                }
                session_count += 1;
                let ws_name = workspace
                    .as_ref()
                    .and_then(|w| w.get("name").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string();
                let ws_path = workspace
                    .as_ref()
                    .and_then(|w| w.get("path").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string();

                let mut last_model = String::new();
                for g in gens {
                    if !g.model_name.is_empty() {
                        last_model = g.model_name.clone();
                    }
                    let has_error = !g.error.trim().is_empty();
                    if g.input_tokens == 0
                        && g.cache_read_tokens == 0
                        && g.output_tokens == 0
                        && !has_error
                    {
                        continue;
                    }
                    let sidx = g.step_indices.first().copied().unwrap_or(g.idx);
                    let ts_ms = times
                        .get(&sidx)
                        .and_then(|t| t.created_ms.or(t.started_ms))
                        .unwrap_or(mtime as f64);
                    let model = if g.model_name.is_empty() {
                        last_model.clone()
                    } else {
                        g.model_name.clone()
                    };
                    let tps = g
                        .streaming_ms
                        .filter(|&ms| ms >= 50.0 && g.output_tokens > 0)
                        .map(|ms| ((g.output_tokens as f64 * 1000.0 / ms) * 10.0).round() / 10.0);
                    let cost = estimate_request_cost_usd(
                        &model,
                        g.input_tokens,
                        g.cache_read_tokens,
                        g.output_tokens,
                    );
                    let ttft = g.ttft_ms.unwrap_or(0.0);
                    let stream_ms = g.streaming_ms.unwrap_or(0.0);
                    let duration_ms = if ttft + stream_ms > 0.0 {
                        Some(ttft + stream_ms)
                    } else {
                        None
                    };
                    let req_id = format!("{conv_id}:{}", g.idx);
                    let account_email =
                        resolve_request_account_email(&req_id, ts_ms, now_secs, ctx, &account_cache);
                    if !account_email.is_empty() {
                        push_email(&account_email);
                        if account_cache.get(&req_id).map(|s| s.as_str()) != Some(&account_email) {
                            account_cache.insert(req_id.clone(), account_email.clone());
                            cache_dirty = true;
                        }
                    }
                    let status_str = if has_error { "error" } else { "success" };
                    let req_val = json!({
                        "id": req_id,
                        "conversationId": conv_id,
                        "timestampMs": ts_ms,
                        "model": model,
                        "status": status_str,
                        "error": if has_error { json!(g.error.trim()) } else { Value::Null },
                        "accountEmail": if account_email.is_empty() { Value::Null } else { json!(account_email) },
                        "inputTokens": g.input_tokens,
                        "cacheReadTokens": g.cache_read_tokens,
                        "outputTokens": g.output_tokens,
                        "thinkingTokens": g.thinking_tokens,
                        "ttftMs": g.ttft_ms,
                        "streamingMs": g.streaming_ms,
                        "durationMs": duration_ms,
                        "tps": tps,
                        "tpsMode": "stream",
                        "tpsDurationMs": g.streaming_ms,
                        "costUsd": cost,
                        "projectName": ws_name,
                        "projectPath": ws_path,
                        "project": if ws_name.is_empty() { Value::Null } else { json!({ "name": ws_name, "path": ws_path }) },
                    });
                    if has_error {
                        all_errors.push(req_val.clone());
                    }
                    all_requests.push(req_val);
                }
            }
        }
    }

    if cache_dirty {
        if let Some(cache_path) = ctx.cache_path.as_deref() {
            // 控制缓存规模上限，仅保留活跃请求键（避免长期运行文件无限膨胀）
            if account_cache.len() > 12_000 {
                let live_ids: std::collections::HashSet<&str> = all_requests
                    .iter()
                    .filter_map(|r| r.get("id").and_then(|v| v.as_str()))
                    .collect();
                account_cache.retain(|k, _| live_ids.contains(k.as_str()));
            }
            save_request_account_cache(cache_path, &account_cache);
        }
    }

    let rates = default_pricing_rates_json();
    let pricing_mode = settings_obj
        .get("pricingMode")
        .and_then(|v| v.as_str())
        .unwrap_or("standard");
    let active_email_norm = ctx.active_email.trim().to_ascii_lowercase();

    json!({
        "ok": true,
        "requests": all_requests,
        "errors": all_errors,
        "sessionCount": session_count,
        "activeAccountEmail": if active_email_norm.is_empty() { Value::Null } else { json!(active_email_norm) },
        "accountEmails": account_emails,
        "rates": rates,
        "pricing": {
            "mode": pricing_mode,
            "rates": rates,
        },
        "settings": settings_obj,
        "fxRate": fx_rates.get("CNY").and_then(|v| v.as_f64()).unwrap_or(7.2),
        "fxRates": fx_rates,
        "updatedAt": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
    })
}

/// 本地会话全文搜索（供原版 `sessions.search` RPC 使用）。
pub fn search_local_sessions(query: &str, max_results: usize) -> Value {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return json!({ "ok": true, "query": query, "results": [], "totalMatches": 0 });
    }
    let Some(app_dir) = app_data_dir() else {
        return json!({ "ok": true, "query": query, "results": [], "totalMatches": 0 });
    };
    let brain_dir = app_dir.join("brain");
    let Ok(entries) = fs::read_dir(&brain_dir) else {
        return json!({ "ok": true, "query": query, "results": [], "totalMatches": 0 });
    };

    let mut convs: Vec<(u128, String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_dir() {
                return None;
            }
            let id = p.file_name()?.to_str()?.to_string();
            let tp = p
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if !tp.is_file() {
                return None;
            }
            Some((file_mtime_millis(&tp), id, tp))
        })
        .collect();
    convs.sort_by(|a, b| b.0.cmp(&a.0));
    convs.truncate(80);

    let scanned_conversations = convs.len();
    let mut results = Vec::new();
    let limit = max_results.clamp(1, 100);
    for (mtime, conv_id, tp) in convs {
        if results.len() >= limit {
            break;
        }
        let Ok(raw) = fs::read_to_string(&tp) else {
            continue;
        };
        let mut title = String::new();
        let mut matched: Option<(String, String, usize, usize)> = None;
        for line in raw.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let stype = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
            let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("");
            if title.is_empty() && stype == "USER_INPUT" {
                title = clean_user_prompt(content)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(60)
                    .collect();
            }
            if matched.is_none() {
                let clean = clean_user_prompt(content);
                let lower = clean.to_ascii_lowercase();
                if let Some(byte_idx) = lower.find(&q) {
                    let char_idx = lower[..byte_idx].chars().count();
                    let q_chars = q.chars().count();
                    let chars: Vec<char> = clean.chars().collect();
                    let start = char_idx.saturating_sub(36);
                    let end = (start + 160).min(chars.len());
                    let snippet: String = chars[start..end].iter().collect();
                    let rel_idx = char_idx.saturating_sub(start);
                    let kind = if stype == "USER_INPUT" {
                        "prompt"
                    } else {
                        "response"
                    };
                    matched = Some((kind.to_string(), snippet, rel_idx, q_chars));
                }
            }
        }
        if let Some((kind, snippet, match_idx, match_len)) = matched {
            results.push(json!({
                "conversationId": conv_id,
                "title": if title.is_empty() { "会话".to_string() } else { title },
                "kind": kind,
                "snippet": snippet,
                "matchIndex": match_idx,
                "matchLength": match_len,
                "updatedAtMs": mtime as u64,
                "matchCount": 1,
            }));
        }
    }

    json!({
        "ok": true,
        "query": query,
        "results": results,
        "scannedConversations": scanned_conversations,
        "totalMatches": results.len(),
    })
}

/// 本地只读检测到的活跃 Agent 会话状态（来自 `~/.gemini/antigravity/conversation_summaries.db`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveAgentActivity {
    pub active_count: usize,
    pub conversation_ids: Vec<String>,
    pub titles: Vec<String>,
}

fn parse_summary_timestamp_secs(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("0001-01-01") {
        return None;
    }
    if let Ok(num) = trimmed.parse::<i64>() {
        if num > 10_000_000_000 {
            return Some(num / 1000);
        }
        return (num > 0).then_some(num);
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp());
    }
    // 兼容 SQLite Go datetime 格式：`2026-12-06 16:23:55.5140268+00:00`
    let normalized = trimmed.replacen(' ', "T", 1);
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&normalized) {
        return Some(dt.timestamp());
    }
    // 兼容 Go `time.Time.String()`：`2026-12-06 16:23:55.5140268 +0000 UTC m=+123.45`
    let strip_mono = trimmed.split(" m=").next().unwrap_or(trimmed).trim();
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f %z %Z",
        "%Y-%m-%d %H:%M:%S %z %Z",
        "%Y-%m-%d %H:%M:%S%.f %z",
        "%Y-%m-%d %H:%M:%S %z",
    ] {
        if let Ok(dt) = chrono::DateTime::parse_from_str(strip_mono, fmt) {
            return Some(dt.timestamp());
        }
    }
    // 兼容无时区偏移 UTC 时间戳：`2026-12-06 16:23:55(.123456)`
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(strip_mono, fmt) {
            return Some(ndt.and_utc().timestamp());
        }
    }
    None
}

/// 零外网只读扫描 `~/.gemini/antigravity/conversation_summaries.db`，识别正在工作中的全部主会话与后台子 Agent。
/// 为避免历史崩溃残留僵尸记录永久阻塞切号，自动忽略超过 6 小时无更新的陈旧行。
/// 自动切号硬锁应调用 `detect_active_agent_activity_checked`，遇 DB 加锁报错时 Fail-Closed 视为繁忙顺延。
pub fn detect_active_agent_activity() -> ActiveAgentActivity {
    detect_active_agent_activity_checked().unwrap_or_default()
}

pub fn detect_active_agent_activity_checked() -> anyhow::Result<ActiveAgentActivity> {
    let Some(dir) = app_data_dir() else {
        return Ok(ActiveAgentActivity::default());
    };
    let db_path = dir.join("conversation_summaries.db");
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    detect_active_agent_activity_in_db_checked(&db_path, now_unix)
}

pub fn detect_active_agent_activity_in_db(db_path: &Path, now_unix: i64) -> ActiveAgentActivity {
    detect_active_agent_activity_in_db_checked(db_path, now_unix).unwrap_or_default()
}

pub fn detect_active_agent_activity_in_db_checked(
    db_path: &Path,
    now_unix: i64,
) -> anyhow::Result<ActiveAgentActivity> {
    use anyhow::Context;
    if !db_path.exists() {
        return Ok(ActiveAgentActivity::default());
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags)
        .with_context(|| format!("只读打开活跃会话库失败: {}", db_path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(1500));
    let _ = conn.execute_batch("PRAGMA query_only = ON;");

    let mut stmt = conn.prepare(
        "SELECT conversation_id, COALESCE(title, ''), COALESCE(status, ''), \
         COALESCE(not_fully_idle, 0), last_modified_time \
         FROM conversation_summaries \
         WHERE COALESCE(killed, 0) = 0 \
           AND (COALESCE(not_fully_idle, 0) != 0 \
                OR (COALESCE(status, '') != '' AND status != 'CASCADE_RUN_STATUS_IDLE')) \
         ORDER BY last_modified_time DESC \
         LIMIT 32",
    )?;

    let rows = stmt.query_map([], |row| {
        let modified_raw = match row.get_ref(4)? {
            rusqlite::types::ValueRef::Text(b) => String::from_utf8_lossy(b).to_string(),
            rusqlite::types::ValueRef::Integer(i) => i.to_string(),
            rusqlite::types::ValueRef::Real(f) => (f as i64).to_string(),
            _ => String::new(),
        };
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            modified_raw,
        ))
    })?;

    const STALE_WINDOW_SECS: i64 = 6 * 3600;
    let mut out = ActiveAgentActivity::default();
    for item in rows {
        let (cid, title, _status, _not_idle, modified_raw) = item?;
        if let Some(ts) = parse_summary_timestamp_secs(&modified_raw) {
            if now_unix > ts && (now_unix - ts) > STALE_WINDOW_SECS {
                continue;
            }
        }
        out.active_count += 1;
        out.conversation_ids.push(cid);
        let clean_title = title.trim();
        if !clean_title.is_empty() {
            out.titles.push(clean_title.to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut n: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (n & 0x7F) as u8;
            n >>= 7;
            if n != 0 {
                b |= 0x80;
            }
            out.push(b);
            if n == 0 {
                break;
            }
        }
    }

    fn push_varint_field(field: u32, val: u64, out: &mut Vec<u8>) {
        encode_varint(((field as u64) << 3) | 0, out);
        encode_varint(val, out);
    }

    fn push_bytes_field(field: u32, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint(((field as u64) << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    #[test]
    fn protobuf_decoder_extracts_context_usage_ttft_and_streaming_ms() {
        let mut usage = Vec::new();
        push_varint_field(2, 12_000, &mut usage);
        push_varint_field(5, 38_000, &mut usage);
        push_varint_field(3, 640, &mut usage);

        let mut ttft = Vec::new();
        push_varint_field(1, 1, &mut ttft);
        push_varint_field(2, 250_000_000, &mut ttft);

        let mut streaming = Vec::new();
        push_varint_field(1, 8, &mut streaming);

        let mut ctx = Vec::new();
        push_varint_field(1, 50_000, &mut ctx);
        push_varint_field(4, 200_000, &mut ctx);

        let mut start = Vec::new();
        push_bytes_field(10, &ctx, &mut start);

        let mut chat = Vec::new();
        push_varint_field(3, 1026, &mut chat);
        push_bytes_field(4, &usage, &mut chat);
        push_bytes_field(9, &start, &mut chat);
        push_bytes_field(11, &ttft, &mut chat);
        push_bytes_field(12, &streaming, &mut chat);

        let mut root = Vec::new();
        push_bytes_field(1, &chat, &mut root);

        let g = decode_generation_blob(0, &root);
        assert_eq!(g.model_name, "Claude Opus 4.6 (Thinking)");
        assert_eq!(g.input_tokens, 12_000);
        assert_eq!(g.cache_read_tokens, 38_000);
        assert_eq!(g.output_tokens, 640);
        assert_eq!(g.ttft_ms, Some(1250.0));
        assert_eq!(g.streaming_ms, Some(8000.0));
        assert_eq!(g.ctx_max_tokens, Some(200_000));
    }

    #[test]
    fn compaction_pending_drops_usage_immediately_until_next_turn() {
        let mut cp_gen = DecodedGen::default();
        cp_gen.step_indices = vec![1968];
        cp_gen.input_tokens = 3_943;
        cp_gen.cache_read_tokens = 485_106;
        cp_gen.output_tokens = 3_480;
        cp_gen.ctx_categories = vec![
            CtxCategory {
                label: "System Prompt".into(),
                tokens: 16_000,
                children: vec![],
            },
            CtxCategory {
                label: "Conversation".into(),
                tokens: 470_000,
                children: vec![],
            },
        ];

        // 刚执行完 /compact（step 1968），未发新消息前应立刻切入压缩估算态，不再卡在 95.5%
        let (pending, pre_pct, used) = resolve_compaction_context_usage(
            Some(&cp_gen),
            489_049,
            Some(512_000),
            Some(1968),
            3_480,
        );
        assert!(pending);
        assert_eq!(pre_pct, Some(95.5));
        assert_eq!(used, 19_480);

        // 下一轮普通对话发出后（step 1970 > 1968），应自动退出 pending 并使用精确服务端用量
        let mut next_gen = DecodedGen::default();
        next_gen.step_indices = vec![1970];
        let (pending2, pre_pct2, used2) = resolve_compaction_context_usage(
            Some(&next_gen),
            24_500,
            Some(512_000),
            Some(1968),
            3_480,
        );
        assert!(!pending2);
        assert_eq!(pre_pct2, None);
        assert_eq!(used2, 24_500);
    }

    #[test]
    fn detect_active_agent_activity_filters_idle_killed_and_stale_rows() {
        let dir = std::env::temp_dir().join(format!(
            "agy-route-active-agent-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let db_path = dir.join("conversation_summaries.db");
        let _ = fs::remove_file(&db_path);

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT,
                status TEXT,
                not_fully_idle INTEGER,
                killed INTEGER,
                last_modified_time TEXT
            )",
            [],
        )
        .unwrap();
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-06T16:30:00+00:00")
            .unwrap()
            .timestamp();
        // 真正运行中的对话
        conn.execute(
            "INSERT INTO conversation_summaries VALUES ('c_run', '正在重构代码', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, '2026-12-06 16:29:50+00:00')",
            [],
        )
        .unwrap();
        // 空闲对话
        conn.execute(
            "INSERT INTO conversation_summaries VALUES ('c_idle', '已完成', 'CASCADE_RUN_STATUS_IDLE', 0, 0, '2026-12-06 16:29:00+00:00')",
            [],
        )
        .unwrap();
        // 已杀死对话
        conn.execute(
            "INSERT INTO conversation_summaries VALUES ('c_kill', '已终止', 'CASCADE_RUN_STATUS_RUNNING', 1, 1, '2026-12-06 16:29:40+00:00')",
            [],
        )
        .unwrap();
        // 超过 6 小时的陈旧崩溃僵尸行
        conn.execute(
            "INSERT INTO conversation_summaries VALUES ('c_stale', '旧崩溃任务', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, '2026-12-06 08:00:00+00:00')",
            [],
        )
        .unwrap();
        drop(conn);

        let act = detect_active_agent_activity_in_db(&db_path, now);
        assert_eq!(act.active_count, 1);
        assert_eq!(act.conversation_ids, vec!["c_run"]);
        assert_eq!(act.titles, vec!["正在重构代码"]);

        let _ = fs::remove_file(&db_path);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn progress_payload_tracks_execution_phases_tasks_and_terminal_states() {
        // 1. 解析 JSON 字符串编码的 update_steps 与带引号路径参数
        let encoded_steps = json!({
            "steps": r#"[{"title":"诊断前端契约","status":"done"},{"title":"修复进度引擎","status":"in_progress"},{"title":"编译验证","status":"pending"}]"#
        });
        let tasks = parse_update_steps_arg(&encoded_steps).expect("parse steps json string");
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0], ("诊断前端契约".into(), "complete".into()));
        assert_eq!(tasks[1], ("修复进度引擎".into(), "running".into()));
        assert_eq!(tasks[2], ("编译验证".into(), "pending".into()));

        let quoted_path = json!("\"E:\\\\repo\\\\src\\\\main.rs\"");
        assert_eq!(unquote_transcript_arg(&quoted_path), "E:\\repo\\src\\main.rs");

        let turns = vec![json!({
            "turnNumber": 1,
            "startedAtMs": 1_000_000.0,
            "completedAtMs": 1_005_000.0,
            "toolCalls": [
                {
                    "stepIndex": 2,
                    "groupKey": "reads",
                    "groupLabel": "文件读取",
                    "itemLabel": "ide_ui.rs",
                    "toolName": "read_file",
                    "durationMs": 120.0
                }
            ]
        })];

        // 2. status=2 + live.toolName -> running / tool / recentActivity 末尾为 running
        let exec_tool = json!({
            "status": 2,
            "live": {
                "waiting": false,
                "lastCase": "runCommand",
                "hasThinking": false,
                "hasResponse": false,
                "toolCallCount": 1,
                "toolName": "run_command",
                "lastActivityAtMs": 1_006_000.0
            }
        });
        let p_tool = build_progress_payload(
            Some(&exec_tool),
            Some(2),
            None,
            false,
            &[],
            false,
            true,
            &turns,
            &tasks,
            Some(0),
            "正在编译测试",
            Some(0),
            false,
            1_008_000.0,
        );
        assert_eq!(p_tool["status"], "running");
        assert_eq!(p_tool["phase"], "tool");
        assert_eq!(p_tool["phaseDetail"], "执行命令");
        assert_eq!(p_tool["tasks"].as_array().unwrap().len(), 3);
        assert_eq!(p_tool["current"], "正在编译测试");
        assert_eq!(p_tool["elapsedMs"], 8000.0);
        assert_eq!(
            p_tool["recentActivity"].as_array().unwrap().last().unwrap()["status"],
            "running"
        );

        // 3. status=2 + live.hasResponse -> running / streaming
        let exec_stream = json!({
            "status": 2,
            "live": {
                "lastCase": "plannerResponse",
                "hasResponse": true,
                "lastActivityAtMs": 1_009_000.0
            }
        });
        let p_stream = build_progress_payload(
            Some(&exec_stream),
            Some(2),
            None,
            false,
            &[],
            false,
            true,
            &turns,
            &tasks,
            Some(0),
            "",
            None,
            false,
            1_010_000.0,
        );
        assert_eq!(p_stream["status"], "running");
        assert_eq!(p_stream["phase"], "streaming");

        // 4. status=1 + terminationReason=2 -> stopped
        let p_stopped = build_progress_payload(
            None,
            Some(1),
            Some(2),
            false,
            &[],
            false,
            false,
            &turns,
            &tasks,
            Some(0),
            "",
            None,
            false,
            1_010_000.0,
        );
        assert_eq!(p_stopped["status"], "stopped");

        // 5. 空闲且已有轮次 -> complete；空会话 -> idle
        let p_done = build_progress_payload(
            None,
            Some(1),
            Some(1),
            false,
            &[],
            false,
            false,
            &turns,
            &[],
            None,
            "",
            None,
            false,
            1_010_000.0,
        );
        assert_eq!(p_done["status"], "complete");

        let p_idle = build_progress_payload(
            None,
            None,
            None,
            false,
            &[],
            false,
            false,
            &[],
            &[],
            None,
            "",
            None,
            false,
            1_010_000.0,
        );
        assert_eq!(p_idle["status"], "idle");
    }

    #[test]
    fn resolve_request_account_email_uses_cache_timeline_and_active_fallback() {
        let mut cache = HashMap::new();
        cache.insert("conv:pinned".to_string(), "pinned@example.com".to_string());

        let ctx = DashboardAttributionContext {
            active_email: "beta@example.com".into(),
            known_emails: vec!["alpha@example.com".into(), "beta@example.com".into()],
            switch_timeline: vec![
                (1_000, "alpha@example.com".into()),
                (2_000, "beta@example.com".into()),
            ],
            cache_path: None,
        };

        // 缓存优先
        assert_eq!(
            resolve_request_account_email("conv:pinned", 1_500_000.0, 2_500, &ctx, &cache),
            "pinned@example.com"
        );
        // 落在 [1000, 2000) 区间 -> alpha
        assert_eq!(
            resolve_request_account_email("conv:1", 1_500_000.0, 2_500, &ctx, &cache),
            "alpha@example.com"
        );
        // 落在 >=2000 区间 -> beta
        assert_eq!(
            resolve_request_account_email("conv:2", 2_100_000.0, 2_500, &ctx, &cache),
            "beta@example.com"
        );
        // 早于首条切号记录且多账号存在 -> 未归属（避免误归）
        assert_eq!(
            resolve_request_account_email("conv:old", 500_000.0, 2_500, &ctx, &cache),
            ""
        );

        // 无切号历史时回退到当前活跃账号
        let single_ctx = DashboardAttributionContext {
            active_email: "solo@example.com".into(),
            known_emails: vec!["solo@example.com".into()],
            switch_timeline: vec![],
            cache_path: None,
        };
        assert_eq!(
            resolve_request_account_email("conv:solo", 500_000.0, 2_500, &single_ctx, &cache),
            "solo@example.com"
        );

        // 内置价格表包含主力模型且层级顺序正确（Carbon = Argon > Neon > Hydrogen，且估算与价格表同源）
        let rates = default_pricing_rates_json();
        let arr = rates.as_array().expect("rates array");
        let rate_of = |m: &str| {
            arr.iter()
                .find(|r| r["model"] == m)
                .unwrap_or_else(|| panic!("missing rate for {m}"))
        };
        let carbon = rate_of("gemini-4-carbon");
        let argon = rate_of("gemini-4-argon");
        let neon = rate_of("gemini-4-neon");
        let hydrogen = rate_of("gemini-4-hydrogen");
        assert_eq!(carbon["input"], 4.0);
        assert_eq!(carbon["output"], 20.0);
        assert_eq!(argon["input"], 4.0);
        assert_eq!(neon["input"], 3.0);
        assert_eq!(hydrogen["input"], 1.5);
        assert!(carbon["input"].as_f64().unwrap() > neon["input"].as_f64().unwrap());
        assert!(neon["input"].as_f64().unwrap() > hydrogen["input"].as_f64().unwrap());
        assert_eq!(estimate_request_cost_usd("Gemini 4 Carbon (High)", 1_000_000, 0, 1_000_000), 24.0);
        assert_eq!(estimate_request_cost_usd("Gemini 4 Neon (High)", 1_000_000, 0, 1_000_000), 18.0);
        assert!(arr.iter().any(|r| r["model"] == "claude-opus-4-6"));
    }
}
