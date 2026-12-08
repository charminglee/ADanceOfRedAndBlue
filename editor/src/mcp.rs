mod bridge;
mod http;
pub mod ops;
pub mod schema;

use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use gpui::{App, AsyncWindowContext, Entity, Window};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::editor::Editor;

use self::http::{DEFAULT_MCP_PORT, RpcEvent, RpcReply, start_http_server};

const PROTOCOL_VERSION: &str = "2025-03-26";
/// 重启后直接恢复顶栏绿灯显示的最大时间窗口（覆盖热重载与快速重启）。
const HOT_RESTORE_WINDOW_SECS: u64 = 120;
/// 持久化会话可无感续期的最长有效期（24 小时）。
const SESSION_TTL_SECS: u64 = 24 * 60 * 60;
/// 常规工具调用刷新磁盘时间戳的最小间隔，避免高频写盘。
const TOUCH_FLUSH_INTERVAL_SECS: u64 = 30;
/// 内存与磁盘保留的最多活跃/可恢复会话数量，避免长跑无限膨胀。
const MAX_SESSIONS: usize = 64;

#[derive(Clone, Debug)]
pub struct ConnectedAgent {
    pub session_id: String,
    pub name: String,
    pub version: Option<String>,
    pub last_tool: Option<String>,
    pub last_active: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedSession {
    session_id: String,
    name: String,
    #[serde(default)]
    version: Option<String>,
    updated_at: u64,
}

struct SessionStore {
    path: PathBuf,
    sessions: HashMap<String, PersistedSession>,
    last_flushed: HashMap<String, u64>,
}

impl SessionStore {
    fn load(path: PathBuf, now: u64) -> Self {
        let mut sessions = HashMap::new();
        if let Ok(bytes) = fs::read(&path)
            && let Ok(list) = serde_json::from_slice::<Vec<PersistedSession>>(&bytes)
        {
            for item in list {
                if !item.session_id.trim().is_empty()
                    && now.saturating_sub(item.updated_at) <= SESSION_TTL_SECS
                {
                    sessions.insert(item.session_id.clone(), item);
                }
            }
        }
        Self {
            path,
            sessions,
            last_flushed: HashMap::new(),
        }
    }

    fn hot_restore_agents(&self, now: u64) -> Vec<ConnectedAgent> {
        let mut recent: Vec<&PersistedSession> = self
            .sessions
            .values()
            .filter(|s| now.saturating_sub(s.updated_at) <= HOT_RESTORE_WINDOW_SECS)
            .collect();
        recent.sort_by_key(|s| s.updated_at);
        let instant_now = Instant::now();
        recent
            .into_iter()
            .map(|s| ConnectedAgent {
                session_id: s.session_id.clone(),
                name: s.name.clone(),
                version: s.version.clone(),
                last_tool: None,
                last_active: instant_now,
            })
            .collect()
    }

    fn lookup(&self, session_id: &str, now: u64) -> Option<PersistedSession> {
        self.sessions
            .get(session_id)
            .filter(|s| now.saturating_sub(s.updated_at) <= SESSION_TTL_SECS)
            .cloned()
    }

    fn upsert(&mut self, session_id: String, name: String, version: Option<String>, now: u64) {
        let clean_name = name.trim();
        let clean_name = if clean_name.is_empty() {
            "MCP Agent".to_owned()
        } else {
            clean_name.to_owned()
        };
        let clean_version = version
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        // 不同客户端或同一宿主的并发会话按 session_id 独立存续，避免后发握手顶掉仍在使用的会话。
        self.sessions.insert(
            session_id.clone(),
            PersistedSession {
                session_id: session_id.clone(),
                name: clean_name,
                version: clean_version,
                updated_at: now,
            },
        );
        self.prune_overflow(now);
        self.last_flushed.insert(session_id, now);
        self.flush(now);
    }

    fn ensure_session(&mut self, session_id: String, now: u64) -> PersistedSession {
        if let Some(saved) = self.lookup(&session_id, now) {
            self.touch(&session_id, now);
            return saved;
        }
        let created = PersistedSession {
            session_id: session_id.clone(),
            name: "MCP Agent".to_owned(),
            version: None,
            updated_at: now,
        };
        self.sessions.insert(session_id.clone(), created.clone());
        self.prune_overflow(now);
        self.last_flushed.insert(session_id, now);
        self.flush(now);
        created
    }

    fn prune_overflow(&mut self, now: u64) {
        self.sessions
            .retain(|_, item| now.saturating_sub(item.updated_at) <= SESSION_TTL_SECS);
        while self.sessions.len() > MAX_SESSIONS {
            let Some(oldest_id) = self
                .sessions
                .iter()
                .min_by_key(|(_, item)| item.updated_at)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            self.sessions.remove(&oldest_id);
            self.last_flushed.remove(&oldest_id);
        }
    }

    fn touch(&mut self, session_id: &str, now: u64) {
        let Some(entry) = self.sessions.get_mut(session_id) else {
            return;
        };
        entry.updated_at = now;
        let last = self.last_flushed.get(session_id).copied().unwrap_or(0);
        if now.saturating_sub(last) >= TOUCH_FLUSH_INTERVAL_SECS {
            self.last_flushed.insert(session_id.to_owned(), now);
            self.flush(now);
        }
    }

    fn remove(&mut self, session_id: &str, now: u64) {
        if self.sessions.remove(session_id).is_some() {
            self.last_flushed.remove(session_id);
            self.flush(now);
        }
    }

    fn flush(&mut self, now: u64) {
        self.prune_overflow(now);
        let list: Vec<&PersistedSession> = self.sessions.values().collect();
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(&list) {
            let tmp_name = format!(
                "{}.tmp",
                self.path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("mcp_sessions.json")
            );
            let tmp_path = self.path.with_file_name(tmp_name);
            if fs::write(&tmp_path, &text).is_ok() {
                if fs::rename(&tmp_path, &self.path).is_err() {
                    let _ = fs::write(&self.path, &text);
                    let _ = fs::remove_file(&tmp_path);
                }
            } else {
                let _ = fs::write(&self.path, &text);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum McpState {
    Starting,
    Listening {
        port: u16,
        endpoint: String,
        agents: Vec<ConnectedAgent>,
    },
    Error(String),
}

impl McpState {
    pub fn endpoint(&self) -> Option<&str> {
        match self {
            Self::Listening { endpoint, .. } => Some(endpoint.as_str()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn agents(&self) -> &[ConnectedAgent] {
        match self {
            Self::Listening { agents, .. } => agents.as_slice(),
            _ => &[],
        }
    }

    pub fn has_session(&self, session_id: &str) -> bool {
        match self {
            Self::Listening { agents, .. } => agents.iter().any(|a| a.session_id == session_id),
            _ => false,
        }
    }

    pub fn record_connected(&mut self, session_id: String, name: String, version: Option<String>) {
        let Self::Listening { agents, .. } = self else {
            return;
        };
        let clean_name = name.trim();
        let clean_name = if clean_name.is_empty() {
            "MCP Agent".to_owned()
        } else {
            clean_name.to_owned()
        };
        let clean_version = version
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let now = Instant::now();
        if let Some(existing) = agents.iter_mut().find(|a| a.session_id == session_id) {
            existing.name = clean_name;
            existing.version = clean_version;
            existing.last_active = now;
            return;
        }
        agents.push(ConnectedAgent {
            session_id,
            name: clean_name,
            version: clean_version,
            last_tool: None,
            last_active: now,
        });
        while agents.len() > MAX_SESSIONS {
            if let Some((oldest_idx, _)) = agents
                .iter()
                .enumerate()
                .min_by_key(|(_, agent)| agent.last_active)
            {
                agents.remove(oldest_idx);
            } else {
                break;
            }
        }
    }

    /// 按首次出现顺序去重返回当前在线 Agent 名称列表，供顶栏徽章展示。
    pub fn distinct_agent_names(&self) -> Vec<&str> {
        let Self::Listening { agents, .. } = self else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for agent in agents {
            let name = agent.name.as_str();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// 从所有在线会话中选取最近一次活跃的工具调用名。
    pub fn latest_tool(&self) -> Option<&str> {
        let Self::Listening { agents, .. } = self else {
            return None;
        };
        agents
            .iter()
            .filter(|agent| agent.last_tool.is_some())
            .max_by_key(|agent| agent.last_active)
            .and_then(|agent| agent.last_tool.as_deref())
    }

    pub fn record_activity(&mut self, session_id: &str, tool: Option<String>) {
        let Self::Listening { agents, .. } = self else {
            return;
        };
        if let Some(agent) = agents.iter_mut().find(|a| a.session_id == session_id) {
            agent.last_active = Instant::now();
            if let Some(tool) = tool {
                agent.last_tool = Some(tool);
            }
        }
    }

    pub fn record_disconnected(&mut self, session_id: &str) -> bool {
        let Self::Listening { agents, .. } = self else {
            return false;
        };
        let before = agents.len();
        agents.retain(|a| a.session_id != session_id);
        agents.len() != before
    }
}

/// 随主程序窗口自动启动内置 MCP 服务器，并将请求接入 GPUI 主线程实时驱动编辑器。
pub fn start(editor: Entity<Editor>, window: &mut Window, cx: &mut App) -> Result<String, String> {
    let preferred_port = env::var("ADRB_MCP_PORT")
        .ok()
        .and_then(|raw| raw.trim().parse::<u16>().ok())
        .unwrap_or(DEFAULT_MCP_PORT);
    let (rpc_tx, rpc_rx) = async_channel::unbounded::<RpcEvent>();
    let (port, endpoint) = match start_http_server(preferred_port, rpc_tx) {
        Ok(bound) => bound,
        Err(error) => {
            editor.update(cx, |ed, cx| {
                ed.mcp_set_state(McpState::Error(error.clone()), cx);
            });
            return Err(error);
        }
    };
    write_runtime_info(port, &endpoint);

    let now = unix_now_secs();
    let mut store = SessionStore::load(sessions_file_path(port), now);
    let restored_agents = store.hot_restore_agents(now);
    editor.update(cx, |ed, cx| {
        ed.mcp_set_state(
            McpState::Listening {
                port,
                endpoint: endpoint.clone(),
                agents: restored_agents,
            },
            cx,
        );
    });

    window
        .spawn(cx, async move |cx| {
            while let Ok(event) = rpc_rx.recv().await {
                match event {
                    RpcEvent::Request {
                        session_id,
                        explicit_session,
                        payload,
                        reply,
                    } => {
                        let response = handle_jsonrpc(
                            &session_id,
                            explicit_session,
                            payload,
                            &mut store,
                            &editor,
                            cx,
                        )
                        .await;
                        let _ = reply.send(response).await;
                    }
                    RpcEvent::Disconnect { session_id } => {
                        store.remove(&session_id, unix_now_secs());
                        let _ = cx.update(|_, app| {
                            editor.update(app, |ed, cx| {
                                ed.mcp_agent_disconnected(&session_id, cx);
                            });
                        });
                    }
                }
            }
        })
        .detach();

    Ok(endpoint)
}

async fn handle_jsonrpc(
    session_id: &str,
    explicit_session: bool,
    payload: Value,
    store: &mut SessionStore,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> RpcReply {
    let Some(obj) = payload.as_object() else {
        return RpcReply::Json(jsonrpc_error(
            Value::Null,
            -32600,
            "JSON-RPC 请求必须为对象",
        ));
    };
    let id = obj.get("id").cloned();
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return match id {
            Some(id) => RpcReply::Json(jsonrpc_error(id, -32600, "缺少有效的 method 字段")),
            None => RpcReply::Accepted,
        };
    };
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    let now = unix_now_secs();

    // 非 initialize 请求若携带了 Mcp-Session-Id：优先命中当前会话，否则从持久化表或本地自动复活，
    // 避免对合法本地客户端返回 404 触发宿主把 MCP 标记为掉线失效。
    if method != "initialize" && explicit_session {
        let active = cx
            .update(|_, app| editor.read(app).mcp_has_session(session_id))
            .unwrap_or(false);
        if !active {
            let saved = store.ensure_session(session_id.to_owned(), now);
            let sid = saved.session_id;
            let name = saved.name;
            let version = saved.version;
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| {
                    ed.mcp_agent_connected(sid, name, version, cx);
                });
            });
        }
    }

    // 无 id 表示 JSON-RPC 通知，按协议不返回响应体。
    let Some(id) = id else {
        if method == "notifications/initialized" {
            let sid = session_id.to_owned();
            store.touch(session_id, now);
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_agent_activity(&sid, None, cx));
            });
        }
        return RpcReply::Accepted;
    };

    let response = match method {
        "initialize" => {
            let client_info = params.get("clientInfo").and_then(Value::as_object);
            let agent_name = client_info
                .and_then(|info| info.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("MCP Agent")
                .to_owned();
            let agent_version = client_info
                .and_then(|info| info.get("version"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let sid = session_id.to_owned();
            store.upsert(sid.clone(), agent_name.clone(), agent_version.clone(), now);
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| {
                    ed.mcp_agent_connected(sid, agent_name, agent_version, cx);
                });
            });

            let client_version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            let negotiated = match client_version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => client_version,
                _ => PROTOCOL_VERSION,
            };
            jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "adrb-editor",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": "ADRB Editor 内置实时 MCP 服务器。所有编辑都会实时同步到正在运行的编辑器界面，支持 16 种转换器事件、Demucs 分轨波形、GLSL 背景编译与 OpenGL 截帧预览。"
                }),
            )
        }
        "ping" => {
            let sid = session_id.to_owned();
            store.touch(session_id, now);
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_agent_activity(&sid, None, cx));
            });
            jsonrpc_ok(id, json!({}))
        }
        "tools/list" => {
            let sid = session_id.to_owned();
            store.touch(session_id, now);
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_agent_activity(&sid, None, cx));
            });
            jsonrpc_ok(id, json!({ "tools": schema::tool_definitions() }))
        }
        "tools/call" => {
            let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
                return RpcReply::Json(jsonrpc_error(id, -32602, "tools/call 缺少工具名 name"));
            };
            let sid = session_id.to_owned();
            let called = tool_name.to_owned();
            store.touch(session_id, now);
            let _ = cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_agent_activity(&sid, Some(called), cx));
            });
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let output = bridge::call_tool(tool_name, &arguments, editor, cx).await;
            jsonrpc_ok(
                id,
                json!({
                    "content": output.content,
                    "isError": output.is_error,
                }),
            )
        }
        "resources/list" => {
            store.touch(session_id, now);
            jsonrpc_ok(
                id,
                json!({ "resources": schema::resource_definitions() }),
            )
        }
        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(Value::as_str) else {
                return RpcReply::Json(jsonrpc_error(id, -32602, "resources/read 缺少 uri"));
            };
            store.touch(session_id, now);
            match bridge::read_resource(uri, editor, cx).await {
                Ok(result) => jsonrpc_ok(id, result),
                Err(error) => jsonrpc_error(id, -32002, &error),
            }
        }
        other => jsonrpc_error(id, -32601, &format!("未支持的 MCP 方法：{other}")),
    };
    RpcReply::Json(response)
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn write_runtime_info(port: u16, endpoint: &str) {
    let path = cache_dir().join("mcp.json");
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let payload = json!({
        "server": "adrb-editor",
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "port": port,
        "url": endpoint,
        "sse_url": format!("http://127.0.0.1:{port}/sse"),
        "health_url": format!("http://127.0.0.1:{port}/health"),
    });
    let _ = fs::write(
        path,
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    );
}

fn sessions_file_path(port: u16) -> PathBuf {
    let filename = if port == DEFAULT_MCP_PORT {
        "mcp_sessions.json".to_owned()
    } else {
        format!("mcp_sessions_{port}.json")
    };
    cache_dir().join(filename)
}

fn cache_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("cache");
    }
    env::temp_dir().join("adrb-editor")
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::{HOT_RESTORE_WINDOW_SECS, McpState, SESSION_TTL_SECS, SessionStore};

    #[test]
    fn tracks_concurrent_same_client_sessions_and_dedupes_display_names() {
        let mut state = McpState::Listening {
            port: 28460,
            endpoint: "http://127.0.0.1:28460/mcp".into(),
            agents: Vec::new(),
        };
        assert!(state.agents().is_empty());

        state.record_connected("s1".into(), "Antigravity".into(), Some("2.0".into()));
        assert_eq!(state.agents().len(), 1);
        assert_eq!(state.agents()[0].name, "Antigravity");

        // 同名同版本的新会话应独立共存而不顶掉仍在使用的 s1
        state.record_connected("s2".into(), "Antigravity".into(), Some("2.0".into()));
        assert_eq!(state.agents().len(), 2);
        assert_eq!(state.distinct_agent_names(), vec!["Antigravity"]);

        // 第二个不同 Agent 同时连接
        state.record_connected("s3".into(), "Claude Code".into(), None);
        assert_eq!(state.agents().len(), 3);
        assert_eq!(
            state.distinct_agent_names(),
            vec!["Antigravity", "Claude Code"]
        );

        state.record_activity("s2", Some("insert_tiles".into()));
        assert_eq!(state.latest_tool(), Some("insert_tiles"));

        assert!(state.record_disconnected("s2"));
        assert_eq!(state.agents().len(), 2);
        assert!(state.has_session("s1"));
        assert!(!state.has_session("s2"));
        assert!(!state.record_disconnected("missing"));
    }

    #[test]
    fn persists_sessions_auto_revives_and_prunes_overflow() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("mcp_sessions.json");
        let t0 = 1_700_000_000u64;

        let mut store = SessionStore::load(path.clone(), t0);
        store.upsert(
            "adrb-100-1".into(),
            "antigravity-client".into(),
            Some("v1.0.0".into()),
            t0,
        );

        // 热重启（30 秒内）：自动恢复到顶栏展示
        let hot = SessionStore::load(path.clone(), t0 + 30);
        let restored = hot.hot_restore_agents(t0 + 30);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].name, "antigravity-client");
        assert!(hot.lookup("adrb-100-1", t0 + 30).is_some());

        // 冷重启（超过 120 秒但在 24 小时内）：顶栏不假显示在线，但携带旧 session 可无感续期
        let t_cold = t0 + HOT_RESTORE_WINDOW_SECS + 60;
        let mut cold = SessionStore::load(path.clone(), t_cold);
        assert!(cold.hot_restore_agents(t_cold).is_empty());
        assert_eq!(
            cold.lookup("adrb-100-1", t_cold).unwrap().name,
            "antigravity-client"
        );

        // 未知或被清理的 session_id 通过 ensure_session 自动无感复活
        let revived = cold.ensure_session("adrb-unknown-9".into(), t_cold);
        assert_eq!(revived.session_id, "adrb-unknown-9");
        assert!(cold.lookup("adrb-unknown-9", t_cold).is_some());

        // 超过 MAX_SESSIONS 时按 updated_at 淘汰最旧会话
        for idx in 0..(super::MAX_SESSIONS + 5) {
            cold.upsert(
                format!("bulk-{idx}"),
                "client".into(),
                None,
                t_cold + idx as u64 + 1,
            );
        }
        assert!(cold.lookup("adrb-100-1", t_cold + 70).is_none());
        assert!(cold.lookup("bulk-68", t_cold + 70).is_some());

        // 超过 24 小时自动过期
        let t_expired = t_cold + SESSION_TTL_SECS + 100;
        let expired = SessionStore::load(path, t_expired);
        assert!(expired.lookup("bulk-68", t_expired).is_none());
    }
}
