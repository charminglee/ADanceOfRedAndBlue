use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender as StdSender},
    },
    thread,
    time::Duration,
};

use async_channel::Sender;
use serde_json::{Value, json};

pub const DEFAULT_MCP_PORT: u16 = 28460;
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const IDLE_KEEP_ALIVE_SECS: u64 = 60;
const IO_TIMEOUT_SECS: u64 = 30;
const SSE_HEARTBEAT_SECS: u64 = 20;

pub enum RpcReply {
    Json(Value),
    Accepted,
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
    sessions: Mutex<HashMap<String, StdSender<String>>>,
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

    fn register(&self) -> (String, mpsc::Receiver<String>) {
        let id = self.next_session_id();
        let (tx, rx) = mpsc::channel();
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
        sender.is_some_and(|tx| tx.send(data).is_ok())
    }
}

struct HttpRequest {
    method: String,
    target: String,
    version: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// 在本地 127.0.0.1 上绑定并启动内置 HTTP MCP 服务器（Streamable HTTP + Legacy SSE）。
pub fn start_http_server(
    preferred_port: u16,
    rpc_tx: Sender<RpcEvent>,
) -> Result<(u16, String), String> {
    let mut bound = None;
    // 快速重启时原端口可能仍在释放中，先短暂重试首选端口，避免无谓漂移到后续端口。
    for attempt in 0..5 {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", preferred_port)) {
            let actual_port = listener
                .local_addr()
                .map(|addr| addr.port())
                .unwrap_or(preferred_port);
            bound = Some((actual_port, listener));
            break;
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(150));
        }
    }
    if bound.is_none() && preferred_port != 0 {
        for offset in 1..16u16 {
            let port = preferred_port.saturating_add(offset);
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                let actual_port = listener
                    .local_addr()
                    .map(|addr| addr.port())
                    .unwrap_or(port);
                bound = Some((actual_port, listener));
                break;
            }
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
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(IO_TIMEOUT_SECS)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);

    loop {
        let Ok(request) = read_http_request(&mut reader, &mut stream) else {
            break;
        };
        let keep_alive = should_keep_alive(&request.version, &request.headers);
        let (path, query) = split_target(&request.target);

        if request.method == "OPTIONS" {
            if write_http_response(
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
                keep_alive,
            )
            .is_err()
                || !keep_alive
            {
                break;
            }
            continue;
        }

        let wrote = match (request.method.as_str(), path) {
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
                write_json_response(&mut stream, 200, "OK", None, &body, keep_alive)
            }
            // MCP Streamable HTTP: GET /mcp（当前不启用服务端主动推送流，按规范返回 405）
            ("GET", "/mcp") => write_http_response(
                &mut stream,
                405,
                "Method Not Allowed",
                &[
                    ("Allow", "POST, DELETE, OPTIONS"),
                    ("Access-Control-Allow-Origin", "*"),
                    ("Content-Type", "text/plain; charset=utf-8"),
                ],
                b"Method Not Allowed",
                keep_alive,
            ),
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
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        None,
                        &err,
                        keep_alive,
                    );
                    if !keep_alive {
                        break;
                    }
                    continue;
                };
                match dispatch_payload(&session_id, explicit_session, payload, rpc_tx) {
                    Ok(RpcReply::Json(response)) => {
                        let body = response.to_string();
                        write_json_response(
                            &mut stream,
                            200,
                            "OK",
                            Some(&session_id),
                            &body,
                            keep_alive,
                        )
                    }
                    Ok(RpcReply::Accepted) => write_http_response(
                        &mut stream,
                        202,
                        "Accepted",
                        &[
                            ("Access-Control-Allow-Origin", "*"),
                            ("Mcp-Session-Id", session_id.as_str()),
                        ],
                        b"",
                        keep_alive,
                    ),
                    Err(message) => {
                        let err = json!({
                            "jsonrpc": "2.0",
                            "id": null,
                            "error": { "code": -32603, "message": message }
                        })
                        .to_string();
                        write_json_response(
                            &mut stream,
                            500,
                            "Internal Server Error",
                            Some(&session_id),
                            &err,
                            keep_alive,
                        )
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
                write_http_response(
                    &mut stream,
                    204,
                    "No Content",
                    &[("Access-Control-Allow-Origin", "*")],
                    b"",
                    keep_alive,
                )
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
                let init_event =
                    format!("event: endpoint\ndata: /messages?sessionId={session_id}\n\n");
                if stream.write_all(init_event.as_bytes()).is_err() || stream.flush().is_err() {
                    sse_clients.unregister(&session_id);
                    return;
                }
                loop {
                    match rx.recv_timeout(Duration::from_secs(SSE_HEARTBEAT_SECS)) {
                        Ok(payload) => {
                            let chunk = format!("event: message\ndata: {payload}\n\n");
                            if stream.write_all(chunk.as_bytes()).is_err() || stream.flush().is_err()
                            {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if stream.write_all(b": keepalive\n\n").is_err()
                                || stream.flush().is_err()
                            {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                sse_clients.unregister(&session_id);
                let _ = rpc_tx.send_blocking(RpcEvent::Disconnect { session_id });
                return;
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
                        keep_alive,
                    );
                    if !keep_alive {
                        break;
                    }
                    continue;
                };
                let Ok(payload) = serde_json::from_slice::<Value>(&request.body) else {
                    let _ = write_http_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &[("Content-Type", "text/plain; charset=utf-8")],
                        b"invalid json",
                        keep_alive,
                    );
                    if !keep_alive {
                        break;
                    }
                    continue;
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
                                keep_alive,
                            );
                            if !keep_alive {
                                break;
                            }
                            continue;
                        }
                        write_http_response(
                            &mut stream,
                            202,
                            "Accepted",
                            &[("Access-Control-Allow-Origin", "*")],
                            b"Accepted",
                            keep_alive,
                        )
                    }
                    Ok(RpcReply::Accepted) => write_http_response(
                        &mut stream,
                        202,
                        "Accepted",
                        &[("Access-Control-Allow-Origin", "*")],
                        b"Accepted",
                        keep_alive,
                    ),
                    Err(error) => write_http_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        &[("Content-Type", "text/plain; charset=utf-8")],
                        error.as_bytes(),
                        keep_alive,
                    ),
                }
            }
            _ => write_http_response(
                &mut stream,
                404,
                "Not Found",
                &[("Content-Type", "text/plain; charset=utf-8")],
                b"Not Found",
                keep_alive,
            ),
        };
        if wrote.is_err() || !keep_alive {
            break;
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

fn read_http_request(
    reader: &mut BufReader<TcpStream>,
    stream: &mut TcpStream,
) -> Result<HttpRequest, String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(IDLE_KEEP_ALIVE_SECS)));
    let mut request_line = String::new();
    let n = reader
        .read_line(&mut request_line)
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("空连接".into());
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(IO_TIMEOUT_SECS)));
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("缺少 HTTP 方法")?.to_owned();
    let target = parts.next().ok_or("缺少 HTTP 路径")?.to_owned();
    let version = parts.next().unwrap_or("HTTP/1.1").to_owned();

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

    if headers
        .get("expect")
        .is_some_and(|v| v.to_ascii_lowercase().contains("100-continue"))
    {
        stream
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .and_then(|_| stream.flush())
            .map_err(|e| e.to_string())?;
    }

    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked_body(reader)?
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
        version,
        headers,
        body,
    })
}

fn should_keep_alive(version: &str, headers: &HashMap<String, String>) -> bool {
    let conn = headers
        .get("connection")
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();
    if version.eq_ignore_ascii_case("HTTP/1.0") {
        conn.split(',').any(|token| token.trim() == "keep-alive")
    } else {
        !conn.split(',').any(|token| token.trim() == "close")
    }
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
    keep_alive: bool,
) -> std::io::Result<()> {
    let mut headers = vec![
        ("Content-Type", "application/json; charset=utf-8"),
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Expose-Headers", "Mcp-Session-Id"),
    ];
    if let Some(id) = session_id {
        headers.push(("Mcp-Session-Id", id));
    }
    write_http_response(stream, status, reason, &headers, body.as_bytes(), keep_alive)
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    keep_alive: bool,
) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status} {reason}\r\n")?;
    for &(name, value) in headers {
        write!(stream, "{name}: {value}\r\n")?;
    }
    let conn_headers = if keep_alive {
        "Connection: keep-alive\r\nKeep-Alive: timeout=60\r\n"
    } else {
        "Connection: close\r\n"
    };
    write!(
        stream,
        "Content-Length: {}\r\n{conn_headers}\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpStream,
        thread,
        time::Duration,
    };

    use serde_json::{Value, json};

    use super::{RpcEvent, RpcReply, start_http_server};

    fn read_response(reader: &mut BufReader<TcpStream>) -> (u16, String, Vec<u8>) {
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        let code = status_line
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let mut headers = String::new();
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" || line == "\n" || line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = v.trim().parse().unwrap();
            }
            headers.push_str(&line);
        }
        let mut body = vec![0u8; content_length];
        if content_length > 0 {
            reader.read_exact(&mut body).unwrap();
        }
        (code, headers, body)
    }

    #[test]
    fn reuses_keep_alive_connection_and_handles_100_continue() {
        let (tx, rx) = async_channel::unbounded();
        thread::spawn(move || {
            while let Ok(event) = rx.recv_blocking() {
                if let RpcEvent::Request {
                    session_id,
                    payload,
                    reply,
                    ..
                } = event
                {
                    let id = payload.get("id").cloned().unwrap_or(Value::Null);
                    let _ = reply.send_blocking(RpcReply::Json(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "session": session_id }
                    })));
                }
            }
        });

        let (port, _) = start_http_server(0, tx).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());

        // 请求 1（HTTP/1.1 默认 keep-alive）
        let req1 = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        write!(
            stream,
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
            req1.len(),
            req1
        )
        .unwrap();
        stream.flush().unwrap();
        let (code1, hdr1, body1) = read_response(&mut reader);
        assert_eq!(code1, 200);
        assert!(hdr1.to_ascii_lowercase().contains("connection: keep-alive"));
        let v1: Value = serde_json::from_slice(&body1).unwrap();
        assert_eq!(v1["id"], json!(1));

        // 同一连接上的请求 2，带 Expect: 100-continue 与 Connection: close
        let req2 = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
        write!(
            stream,
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nExpect: 100-continue\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            req2.len()
        )
        .unwrap();
        stream.flush().unwrap();
        let (code_cont, _, _) = read_response(&mut reader);
        assert_eq!(code_cont, 100);

        stream.write_all(req2.as_bytes()).unwrap();
        stream.flush().unwrap();
        let (code2, hdr2, body2) = read_response(&mut reader);
        assert_eq!(code2, 200);
        assert!(hdr2.to_ascii_lowercase().contains("connection: close"));
        let v2: Value = serde_json::from_slice(&body2).unwrap();
        assert_eq!(v2["id"], json!(2));

        // Connection: close 后服务端主动关闭，再次读取返回 EOF
        let mut eof_line = String::new();
        assert_eq!(reader.read_line(&mut eof_line).unwrap(), 0);
    }
}
