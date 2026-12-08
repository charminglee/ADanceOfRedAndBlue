use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}},
    thread,
    time::Duration,
};

use async_channel::Sender;
use serde_json::{Value, json};

pub const DEFAULT_MCP_PORT: u16 = 28460;
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

pub enum RpcReply {
    Json(Value),
    Accepted,
    SessionNotFound,
}

pub enum RpcEvent {
    Request {
        session_id: String,
        explicit_session: bool,
        payload: Value,
        reply: async_channel::Sender<RpcReply>,
    },
    Disconnect {
        session_id: String,
    },
}

struct SseClients {
    next_id: AtomicU64,
    sessions: Mutex<HashMap<String, Sender<String>>>,
}

impl SseClients {
    fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn next_session_id(&self) -> String {
        format!(
            "adrb-{}-{:x}",
            std::process::id(),
            self.next_id.fetch_add(1, Ordering::Relaxed)
        )
    }

    fn register(&self) -> (String, async_channel::Receiver<String>) {
        let id = self.next_session_id();
        let (tx, rx) = async_channel::unbounded();
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(id.clone(), tx);
        }
        (id, rx)
    }

    fn unregister(&self, id: &str) {
        if let Ok(mut map) = self.sessions.lock() {
            map.remove(id);
        }
    }

    fn send(&self, id: &str, data: String) -> bool {
        let sender = self
            .sessions
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned());
        sender.is_some_and(|tx| tx.send_blocking(data).is_ok())
    }
}

struct HttpRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// 在本地 127.0.0.1 上绑定并启动内置 HTTP MCP 服务器（Streamable HTTP + Legacy SSE）。
pub fn start_http_server(
    preferred_port: u16,
    rpc_tx: Sender<RpcEvent>,
) -> Result<(u16, String), String> {
    let mut bound = None;
    for offset in 0..16u16 {
        let port = preferred_port.saturating_add(offset);
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            bound = Some((port, listener));
            break;
        }
    }
    let (port, listener) = bound
        .ok_or_else(|| format!("无法在 127.0.0.1:{preferred_port}.. 绑定 MCP 监听端口"))?;
    let endpoint = format!("http://127.0.0.1:{port}/mcp");
    let sse_clients = Arc::new(SseClients::new());
    let server_endpoint = endpoint.clone();

    thread::Builder::new()
        .name("adrb-mcp-http".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    continue;
                };
                let rpc_tx = rpc_tx.clone();
                let sse_clients = Arc::clone(&sse_clients);
                let endpoint = server_endpoint.clone();
                let _ = thread::Builder::new()
                    .name("adrb-mcp-conn".into())
                    .spawn(move || {
                        handle_connection(stream, port, &endpoint, &rpc_tx, &sse_clients);
                    });
            }
        })
        .map_err(|error| format!("启动 MCP HTTP 线程失败 · {error}"))?;

    Ok((port, endpoint))
}

fn handle_connection(
    mut stream: TcpStream,
    port: u16,
    endpoint: &str,
    rpc_tx: &Sender<RpcEvent>,
    sse_clients: &Arc<SseClients>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(request) = read_http_request(&mut stream) else {
        return;
    };
    let (path, query) = split_target(&request.target);

    if request.method == "OPTIONS" {
        let _ = write_http_response(
            &mut stream,
            204,
            "No Content",
            &[
                ("Access-Control-Allow-Origin", "*"),
                ("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS"),
                (
                    "Access-Control-Allow-Headers",
                    "Content-Type, Accept, Mcp-Session-Id, MCP-Protocol-Version",
                ),
            ],
            b"",
        );
        return;
    }

    match (request.method.as_str(), path) {
        ("GET", "/health") => {
            let body = json!({
                "ok": true,
                "server": "adrb-editor",
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
                "port": port,
                "endpoint": endpoint,
                "sse_endpoint": format!("http://127.0.0.1:{port}/sse"),
            })
            .to_string();
            let _ = write_json_response(&mut stream, 200, "OK", None, &body);
        }
        // MCP Streamable HTTP: GET /mcp（当前不启用服务端主动推送流，按规范返回 405）
        ("GET", "/mcp") => {
            let _ = write_http_response(
                &mut stream,
                405,
                "Method Not Allowed",
                &[
                    ("Allow", "POST, DELETE, OPTIONS"),
                    ("Access-Control-Allow-Origin", "*"),
                    ("Content-Type", "text/plain; charset=utf-8"),
                ],
                b"Method Not Allowed",
            );
        }
        // MCP Streamable HTTP: POST /mcp
        ("POST", "/mcp") => {
            let header_session = request
                .headers
                .get("mcp-session-id")
                .filter(|id| !id.trim().is_empty())
                .cloned();
            let explicit_session = header_session.is_some();
            let session_id = header_session.unwrap_or_else(|| sse_clients.next_session_id());
            let Ok(payload) = serde_json::from_slice::<Value>(&request.body) else {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": "无效的 JSON-RPC 请求体" }
                })
                .to_string();
                let _ = write_json_response(&mut stream, 400, "Bad Request", None, &err);
                return;
            };
            match dispatch_payload(&session_id, explicit_session, payload, rpc_tx) {
                Ok(RpcReply::Json(response)) => {
                    let body = response.to_string();
                    let _ = write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        Some(&session_id),
                        &body,
                    );
                }
                Ok(RpcReply::Accepted) => {
                    let _ = write_http_response(
                        &mut stream,
                        202,
                        "Accepted",
                        &[
                            ("Access-Control-Allow-Origin", "*"),
                            ("Mcp-Session-Id", session_id.as_str()),
                        ],
                        b"",
                    );
                }
                Ok(RpcReply::SessionNotFound) => {
                    let err = json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": {
                            "code": -32001,
                            "message": "MCP 会话已过期或不存在，请重新 initialize"
                        }
                    })
                    .to_string();
                    let _ = write_json_response(&mut stream, 404, "Not Found", None, &err);
                }
                Err(message) => {
                    let err = json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": { "code": -32603, "message": message }
                    })
                    .to_string();
                    let _ = write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        Some(&session_id),
                        &err,
                    );
                }
            }
        }
        ("DELETE", "/mcp") => {
            if let Some(session_id) = request
                .headers
                .get("mcp-session-id")
                .filter(|id| !id.trim().is_empty())
                .cloned()
            {
                let _ = rpc_tx.send_blocking(RpcEvent::Disconnect { session_id });
            }
            let _ = write_http_response(
                &mut stream,
                204,
                "No Content",
                &[("Access-Control-Allow-Origin", "*")],
                b"",
            );
        }
        // Legacy MCP SSE: GET /sse
        ("GET", "/sse") => {
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
            let (session_id, rx) = sse_clients.register();
            let header = concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: text/event-stream; charset=utf-8\r\n",
                "Cache-Control: no-cache\r\n",
                "Connection: keep-alive\r\n",
                "Access-Control-Allow-Origin: *\r\n",
                "\r\n"
            );
            if stream.write_all(header.as_bytes()).is_err() {
                sse_clients.unregister(&session_id);
                return;
            }
            let init_event = format!("event: endpoint\ndata: /messages?sessionId={session_id}\n\n");
            if stream.write_all(init_event.as_bytes()).is_err() || stream.flush().is_err() {
                sse_clients.unregister(&session_id);
                return;
            }
            loop {
                match rx.recv_blocking() {
                    Ok(payload) => {
                        let chunk = format!("event: message\ndata: {payload}\n\n");
                        if stream.write_all(chunk.as_bytes()).is_err() || stream.flush().is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            sse_clients.unregister(&session_id);
            let _ = rpc_tx.send_blocking(RpcEvent::Disconnect { session_id });
        }
        // Legacy MCP SSE: POST /messages?sessionId=...
        ("POST", "/messages") => {
            let Some(session_id) = query_param(query, "sessionId") else {
                let _ = write_http_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    &[("Content-Type", "text/plain; charset=utf-8")],
                    b"missing sessionId",
                );
                return;
            };
            let Ok(payload) = serde_json::from_slice::<Value>(&request.body) else {
                let _ = write_http_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    &[("Content-Type", "text/plain; charset=utf-8")],
                    b"invalid json",
                );
                return;
            };
            match dispatch_payload(&session_id, false, payload, rpc_tx) {
                Ok(RpcReply::Json(response)) => {
                    if !sse_clients.send(&session_id, response.to_string()) {
                        let _ = write_http_response(
                            &mut stream,
                            404,
                            "Not Found",
                            &[("Content-Type", "text/plain; charset=utf-8")],
                            b"unknown session",
                        );
                        return;
                    }
                    let _ = write_http_response(
                        &mut stream,
                        202,
                        "Accepted",
                        &[("Access-Control-Allow-Origin", "*")],
                        b"Accepted",
                    );
                }
                Ok(RpcReply::Accepted) => {
                    let _ = write_http_response(
                        &mut stream,
                        202,
                        "Accepted",
                        &[("Access-Control-Allow-Origin", "*")],
                        b"Accepted",
                    );
                }
                Ok(RpcReply::SessionNotFound) => {
                    let _ = write_http_response(
                        &mut stream,
                        404,
                        "Not Found",
                        &[("Content-Type", "text/plain; charset=utf-8")],
                        b"unknown session",
                    );
                }
                Err(error) => {
                    let _ = write_http_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        &[("Content-Type", "text/plain; charset=utf-8")],
                        error.as_bytes(),
                    );
                }
            }
        }
        _ => {
            let _ = write_http_response(
                &mut stream,
                404,
                "Not Found",
                &[("Content-Type", "text/plain; charset=utf-8")],
                b"Not Found",
            );
        }
    }
}

fn dispatch_payload(
    session_id: &str,
    explicit_session: bool,
    payload: Value,
    rpc_tx: &Sender<RpcEvent>,
) -> Result<RpcReply, String> {
    if let Value::Array(batch) = payload {
        if batch.is_empty() {
            return Ok(RpcReply::Json(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": "空批处理请求无效" }
            })));
        }
        let mut responses = Vec::new();
        for item in batch {
            match dispatch_single(session_id, explicit_session, item, rpc_tx)? {
                RpcReply::Json(resp) => responses.push(resp),
                RpcReply::Accepted => {}
                RpcReply::SessionNotFound => return Ok(RpcReply::SessionNotFound),
            }
        }
        return Ok(if responses.is_empty() {
            RpcReply::Accepted
        } else {
            RpcReply::Json(Value::Array(responses))
        });
    }
    dispatch_single(session_id, explicit_session, payload, rpc_tx)
}

fn dispatch_single(
    session_id: &str,
    explicit_session: bool,
    payload: Value,
    rpc_tx: &Sender<RpcEvent>,
) -> Result<RpcReply, String> {
    let (reply_tx, reply_rx) = async_channel::bounded(1);
    rpc_tx
        .send_blocking(RpcEvent::Request {
            session_id: session_id.to_owned(),
            explicit_session,
            payload,
            reply: reply_tx,
        })
        .map_err(|_| "ADRB Editor 主循环已关闭".to_owned())?;
    reply_rx
        .recv_blocking()
        .map_err(|_| "等待编辑器响应失败".to_owned())
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut request_line = String::new();
    let n = reader
        .read_line(&mut request_line)
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("空连接".into());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("缺少 HTTP 方法")?.to_owned();
    let target = parts.next().ok_or("缺少 HTTP 路径")?.to_owned();

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }

    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked_body(&mut reader)?
    } else if let Some(len_str) = headers.get("content-length") {
        let length: usize = len_str.parse().map_err(|_| "无效 Content-Length")?;
        if length > MAX_BODY_BYTES {
            return Err("请求体超过限制".into());
        }
        let mut buf = vec![0u8; length];
        reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
        buf
    } else {
        Vec::new()
    };

    Ok(HttpRequest {
        method,
        target,
        headers,
        body,
    })
}

fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        reader.read_line(&mut size_line).map_err(|e| e.to_string())?;
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16).map_err(|_| "无效分块长度")?;
        if size == 0 {
            let mut trailer = String::new();
            let _ = reader.read_line(&mut trailer);
            break;
        }
        if out.len().saturating_add(size) > MAX_BODY_BYTES {
            return Err("分块请求体超过限制".into());
        }
        let mut chunk = vec![0u8; size];
        reader.read_exact(&mut chunk).map_err(|e| e.to_string())?;
        out.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        let _ = reader.read_exact(&mut crlf);
    }
    Ok(out)
}

fn split_target(target: &str) -> (&str, &str) {
    match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(v.to_owned());
        }
    }
    None
}

fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    session_id: Option<&str>,
    body: &str,
) -> std::io::Result<()> {
    let mut headers = vec![
        ("Content-Type", "application/json; charset=utf-8"),
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Expose-Headers", "Mcp-Session-Id"),
    ];
    if let Some(id) = session_id {
        headers.push(("Mcp-Session-Id", id));
    }
    write_http_response(stream, status, reason, &headers, body.as_bytes())
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status} {reason}\r\n")?;
    for &(name, value) in headers {
        write!(stream, "{name}: {value}\r\n")?;
    }
    write!(
        stream,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}
