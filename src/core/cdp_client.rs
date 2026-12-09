//! 纯 Rust 零外部依赖异步全双工 RFC 6455 本地回环 CDP WebSocket 客户端。
//! 支持并发 `send(method, params)`、服务端大帧分片重组、Ping/Pong 心跳与实时事件流 (`Runtime.bindingCalled` 等)。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, broadcast, mpsc, oneshot};
use tokio::time::timeout;
use url::Url;

#[derive(Clone, Debug)]
pub struct CdpEvent {
    pub method: String,
    pub params: Value,
}

enum OutboundFrame {
    Text(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

#[derive(Clone)]
pub struct CdpClient {
    next_id: Arc<AtomicU64>,
    tx: mpsc::UnboundedSender<OutboundFrame>,
    evt_broadcast_tx: broadcast::Sender<CdpEvent>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    closed: Arc<AtomicBool>,
}

impl CdpClient {
    /// 连接到本地回环 `ws://127.0.0.1:<port>/devtools/page/...`，返回 `(CdpClient, event_rx)`。
    pub async fn connect(
        ws_url: &str,
        connect_timeout: Duration,
    ) -> Result<(Self, mpsc::UnboundedReceiver<CdpEvent>)> {
        let parsed = Url::parse(ws_url)?;
        if parsed.scheme() != "ws" {
            bail!("仅支持本地明文 ws:// CDP 地址");
        }
        let host = parsed.host_str().unwrap_or("127.0.0.1");
        if host != "127.0.0.1" && host != "localhost" && host != "::1" && host != "[::1]" {
            bail!("安全拦截：拒绝连接非回环 CDP 主机 {host}");
        }
        let connect_host = if host == "localhost" {
            "127.0.0.1"
        } else {
            host.trim_matches(|c| c == '[' || c == ']')
        };
        let port = parsed.port().unwrap_or(80);
        let mut path_q = parsed.path().to_string();
        if let Some(q) = parsed.query() {
            path_q.push('?');
            path_q.push_str(q);
        }

        let (stream, initial_pending) = timeout(connect_timeout, async move {
            let mut stream = TcpStream::connect((connect_host, port)).await?;
            let _ = stream.set_nodelay(true);

            let key_bytes: [u8; 16] = rand::random();
            let ws_key = STANDARD.encode(key_bytes);
            let req = format!(
                "GET {path_q} HTTP/1.1\r\n\
                 Host: 127.0.0.1:{port}\r\n\
                 Upgrade: websocket\r\n\
                 Connection: Upgrade\r\n\
                 Sec-WebSocket-Key: {ws_key}\r\n\
                 Sec-WebSocket-Version: 13\r\n\r\n"
            );
            stream.write_all(req.as_bytes()).await?;

            let mut buf = Vec::with_capacity(1024);
            let mut tmp = [0u8; 512];
            let hdr_end = loop {
                let n = stream.read(&mut tmp).await?;
                if n == 0 {
                    bail!("CDP WebSocket 握手提前断开");
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                if buf.len() > 16 * 1024 {
                    bail!("CDP 握手响应头过大");
                }
            };
            let hdr_str = String::from_utf8_lossy(&buf[..hdr_end]);
            if !hdr_str.lines().next().unwrap_or_default().contains("101") {
                bail!(
                    "CDP WebSocket 升级失败: {}",
                    hdr_str.lines().next().unwrap_or_default()
                );
            }
            let leftover = buf[hdr_end..].to_vec();
            Ok::<_, anyhow::Error>((stream, leftover))
        })
        .await
        .map_err(|_| anyhow!("连接本地 CDP WebSocket 超时"))??;

        let (read_half, mut write_half) = stream.into_split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<OutboundFrame>();
        let (evt_tx, evt_rx) = mpsc::unbounded_channel::<CdpEvent>();
        let (evt_broadcast_tx, _) = broadcast::channel::<CdpEvent>(256);
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        // 写协程
        let closed_w = closed.clone();
        let shutdown_tx_w = shutdown_tx.clone();
        tokio::spawn(async move {
            while let Some(frame) = out_rx.recv().await {
                let res = match frame {
                    OutboundFrame::Text(payload) => {
                        ws_write_client_frame(&mut write_half, 0x1, &payload).await
                    }
                    OutboundFrame::Pong(payload) => {
                        ws_write_client_frame(&mut write_half, 0xA, &payload).await
                    }
                    OutboundFrame::Close => {
                        let _ = ws_write_client_frame(&mut write_half, 0x8, &[]).await;
                        break;
                    }
                };
                if res.is_err() {
                    break;
                }
            }
            let _ = write_half.shutdown().await;
            closed_w.store(true, Ordering::SeqCst);
            let _ = shutdown_tx_w.send(true);
        });

        // 读协程（监听关闭通知防止对端不回 Close/FIN 导致协程与 out_tx 永久泄漏；限制分片总长 64MB）
        let pending_r = pending.clone();
        let out_tx_r = out_tx.clone();
        let evt_bcast_r = evt_broadcast_tx.clone();
        let closed_r = closed.clone();
        let shutdown_tx_r = shutdown_tx.clone();
        tokio::spawn(async move {
            const MAX_ASSEMBLED_BYTES: usize = 64 * 1024 * 1024;
            let mut reader = read_half;
            let mut buf = initial_pending;
            let mut assembled = Vec::new();
            let mut in_text_msg = false;

            loop {
                let frame_res = tokio::select! {
                    res = shutdown_rx.changed() => {
                        if res.is_err() || *shutdown_rx.borrow() {
                            break;
                        }
                        continue;
                    }
                    f = ws_read_frame(&mut reader, &mut buf) => f,
                };
                match frame_res {
                    Ok((opcode, fin, payload)) => match opcode {
                        0x1 => {
                            assembled.clear();
                            if payload.len() > MAX_ASSEMBLED_BYTES {
                                break;
                            }
                            assembled.extend_from_slice(&payload);
                            in_text_msg = true;
                            if fin {
                                in_text_msg = false;
                                handle_text_message(&assembled, &pending_r, &evt_tx, &evt_bcast_r)
                                    .await;
                                assembled.clear();
                            }
                        }
                        0x0 => {
                            if in_text_msg {
                                if assembled.len().saturating_add(payload.len())
                                    > MAX_ASSEMBLED_BYTES
                                {
                                    break;
                                }
                                assembled.extend_from_slice(&payload);
                                if fin {
                                    in_text_msg = false;
                                    handle_text_message(
                                        &assembled,
                                        &pending_r,
                                        &evt_tx,
                                        &evt_bcast_r,
                                    )
                                    .await;
                                    assembled.clear();
                                }
                            }
                        }
                        0x9 => {
                            let _ = out_tx_r.send(OutboundFrame::Pong(payload));
                        }
                        0x8 => break,
                        _ => {}
                    },
                    Err(_) => break,
                }
            }

            closed_r.store(true, Ordering::SeqCst);
            let _ = shutdown_tx_r.send(true);
            let _ = out_tx_r.send(OutboundFrame::Close);
            let mut guard = pending_r.lock().await;
            for (_, tx) in guard.drain() {
                let _ = tx.send(Err(anyhow!("CDP 连接已断开")));
            }
        });

        Ok((
            Self {
                next_id: Arc::new(AtomicU64::new(1)),
                tx: out_tx,
                evt_broadcast_tx,
                shutdown_tx,
                pending,
                closed,
            },
            evt_rx,
        ))
    }

    /// 订阅并发 CDP 事件广播（用于 `Debugger.paused` 等按需一次性事件监听，不影响主 `evt_rx` 循环）。
    pub fn subscribe_events(&self) -> broadcast::Receiver<CdpEvent> {
        self.evt_broadcast_tx.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = self.tx.send(OutboundFrame::Close);
        let _ = self.shutdown_tx.send(true);
    }

    pub async fn send(&self, method: &str, params: Value, op_timeout: Duration) -> Result<Value> {
        if self.is_closed() {
            bail!("CDP 连接已关闭");
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (res_tx, res_rx) = oneshot::channel();
        self.pending.lock().await.insert(id, res_tx);

        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        })
        .to_string()
        .into_bytes();

        if self.tx.send(OutboundFrame::Text(payload)).is_err() {
            self.pending.lock().await.remove(&id);
            bail!("CDP 写入通道已关闭");
        }

        match timeout(op_timeout, res_rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(e))) => Err(e),
            Ok(Err(_)) => Err(anyhow!("CDP 响应通道被提前释放")),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(anyhow!("CDP 命令 {method} 超时"))
            }
        }
    }

    /// 快捷调用 `Runtime.evaluate`（不等待 Promise）。
    pub async fn eval_fire_and_forget(&self, expression: &str, context_id: Option<i64>) {
        let mut params = json!({ "expression": expression });
        if let Some(cid) = context_id {
            params["contextId"] = json!(cid);
        }
        let _ = self
            .send("Runtime.evaluate", params, Duration::from_secs(3))
            .await;
    }
}

async fn handle_text_message(
    bytes: &[u8],
    pending: &Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    evt_tx: &mpsc::UnboundedSender<CdpEvent>,
    evt_broadcast_tx: &broadcast::Sender<CdpEvent>,
) {
    let Ok(val) = serde_json::from_slice::<Value>(bytes) else {
        return;
    };
    if let Some(id) = val.get("id").and_then(|v| v.as_u64()) {
        if let Some(tx) = pending.lock().await.remove(&id) {
            if let Some(err) = val.get("error") {
                let msg = err
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CDP RPC 错误");
                let _ = tx.send(Err(anyhow!("{msg}")));
            } else {
                let _ = tx.send(Ok(val.get("result").cloned().unwrap_or(Value::Null)));
            }
        }
    } else if let Some(method) = val.get("method").and_then(|v| v.as_str()) {
        let evt = CdpEvent {
            method: method.to_string(),
            params: val.get("params").cloned().unwrap_or(Value::Null),
        };
        let _ = evt_broadcast_tx.send(evt.clone());
        let _ = evt_tx.send(evt);
    }
}

async fn ws_write_client_frame<W: AsyncWriteExt + Unpin>(
    writer: &mut W,
    opcode: u8,
    payload: &[u8],
) -> Result<()> {
    let mask: [u8; 4] = rand::random();
    let len = payload.len();
    let mut header = Vec::with_capacity(14);
    header.push(0x80 | (opcode & 0x0F));
    if len < 126 {
        header.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        header.push(0x80 | 126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(0x80 | 127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    header.extend_from_slice(&mask);

    let mut masked = Vec::with_capacity(len);
    for (i, &b) in payload.iter().enumerate() {
        masked.push(b ^ mask[i & 3]);
    }
    writer.write_all(&header).await?;
    writer.write_all(&masked).await?;
    Ok(())
}

async fn read_exact_from_buf<R: AsyncReadExt + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    need: usize,
) -> Result<Vec<u8>> {
    while buf.len() < need {
        let mut tmp = [0u8; 4096];
        let n = reader.read(&mut tmp).await?;
        if n == 0 {
            bail!("CDP WebSocket EOF");
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let out = buf.drain(..need).collect();
    Ok(out)
}

async fn ws_read_frame<R: AsyncReadExt + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> Result<(u8, bool, Vec<u8>)> {
    let hdr = read_exact_from_buf(reader, buf, 2).await?;
    let fin = (hdr[0] & 0x80) != 0;
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as usize;
    if len == 126 {
        let ext = read_exact_from_buf(reader, buf, 2).await?;
        len = u16::from_be_bytes([ext[0], ext[1]]) as usize;
    } else if len == 127 {
        let ext = read_exact_from_buf(reader, buf, 8).await?;
        len = u64::from_be_bytes([
            ext[0], ext[1], ext[2], ext[3], ext[4], ext[5], ext[6], ext[7],
        ]) as usize;
    }
    // 限制单帧上限 64MB 防恶意 OOM
    if len > 64 * 1024 * 1024 {
        bail!("CDP 帧体积超限: {len}");
    }
    let mask_key = if masked {
        let m = read_exact_from_buf(reader, buf, 4).await?;
        Some([m[0], m[1], m[2], m[3]])
    } else {
        None
    };
    let mut payload = read_exact_from_buf(reader, buf, len).await?;
    if let Some(m) = mask_key {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i & 3];
        }
    }
    Ok((opcode, fin, payload))
}
