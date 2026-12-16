//! The Discord window (design §4.1). Discord carries the household index and
//! Michael's commands; bodies stay on household hardware (§7 Decision 2). The
//! adapter logic is transport-agnostic: rehearsals run it against the scripted
//! mock transport, production runs it against the real gateway with Tally's own
//! bot token (created by Michael — see the build report's Michael-steps).
use relay_core::adapters::IndexEntry;
use relay_core::ops::{OpResult, RoomError, RoomOp};
use relay_core::Room;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------------------
// transport
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum DiscordEvent {
    #[serde(rename = "message_create")]
    MessageCreate { id: String, channel_id: String, author_id: String, content: String },
    #[serde(rename = "message_update")]
    MessageUpdate { id: String, channel_id: String, content: String },
    #[serde(rename = "message_delete")]
    MessageDelete { id: String, channel_id: String },
}

pub trait DiscordTransport {
    fn poll_events(&mut self) -> Vec<DiscordEvent>;
    fn post_message(&mut self, channel_id: &str, content: &str) -> Result<String, String>;
    fn edit_message(&mut self, channel_id: &str, message_id: &str, content: &str) -> Result<(), String>;
    fn delete_message(&mut self, channel_id: &str, message_id: &str) -> Result<(), String>;
    fn bot_user_id(&self) -> Option<String>;
}

/// Scripted transport for rehearsal: events are fed from a scenario; every action
/// the adapter takes is recorded verbatim for the evidence transcript.
#[derive(Default)]
pub struct MockTransport {
    pub queued: Vec<DiscordEvent>,
    pub actions: Vec<serde_json::Value>,
    messages: HashMap<String, String>,
    seq: u64,
}

impl MockTransport {
    pub fn feed(&mut self, events: Vec<DiscordEvent>) {
        self.queued.extend(events);
    }
}

impl DiscordTransport for MockTransport {
    fn poll_events(&mut self) -> Vec<DiscordEvent> {
        std::mem::take(&mut self.queued)
    }
    fn post_message(&mut self, channel_id: &str, content: &str) -> Result<String, String> {
        self.seq += 1;
        let id = format!("mock-msg-{}", self.seq);
        self.messages.insert(id.clone(), content.to_string());
        self.actions.push(serde_json::json!({"action": "post", "channel": channel_id, "id": id, "content": content}));
        Ok(id)
    }
    fn edit_message(&mut self, channel_id: &str, message_id: &str, content: &str) -> Result<(), String> {
        if !self.messages.contains_key(message_id) {
            return Err(format!("no such message {message_id}"));
        }
        self.messages.insert(message_id.to_string(), content.to_string());
        self.actions.push(serde_json::json!({"action": "edit", "channel": channel_id, "id": message_id, "content": content}));
        Ok(())
    }
    fn delete_message(&mut self, channel_id: &str, message_id: &str) -> Result<(), String> {
        self.messages.remove(message_id);
        self.actions.push(serde_json::json!({"action": "delete", "channel": channel_id, "id": message_id}));
        Ok(())
    }
    fn bot_user_id(&self) -> Option<String> {
        Some("tally-bot".to_string())
    }
}

/// The real gateway transport: a minimal Discord gateway client (identify,
/// heartbeat, dispatch) plus REST for message operations. Used only in `live`
/// mode with the bot token Michael creates; rehearsal never touches it.
pub struct GatewayTransport {
    token: String,
    rx: std::sync::mpsc::Receiver<DiscordEvent>,
    bot_id: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    agent: ureq::Agent,
}

impl GatewayTransport {
    pub fn connect(token: &str) -> Result<GatewayTransport, String> {
        let (tx, rx) = std::sync::mpsc::channel::<DiscordEvent>();
        let bot_id = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let token_owned = token.to_string();
        let bot_id_thread = bot_id.clone();
        std::thread::spawn(move || {
            if let Err(e) = gateway_loop(&token_owned, tx, bot_id_thread) {
                eprintln!("relay-discord: gateway loop ended: {e}");
            }
        });
        Ok(GatewayTransport {
            token: token.to_string(),
            rx,
            bot_id,
            agent: ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build(),
        })
    }

    fn rest(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
        let url = format!("https://discord.com/api/v10{path}");
        let auth = format!("Bot {}", self.token);
        let req = match method {
            "POST" => self.agent.post(&url),
            "PATCH" => self.agent.request("PATCH", &url),
            "DELETE" => self.agent.delete(&url),
            _ => self.agent.get(&url),
        }
        .set("Authorization", &auth)
        .set("Content-Type", "application/json");
        let resp = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        }
        .map_err(|e| format!("discord rest: {e}"))?;
        resp.into_json().map_err(|e| format!("discord rest body: {e}"))
    }
}

fn gateway_loop(
    token: &str,
    tx: std::sync::mpsc::Sender<DiscordEvent>,
    bot_id: std::sync::Arc<std::sync::Mutex<Option<String>>>,
) -> Result<(), String> {
    let stream = std::net::TcpStream::connect(("gateway.discord.gg", 443))
        .map_err(|e| format!("gateway tcp: {e}"))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(1000)))
        .map_err(|e| e.to_string())?;
    let (mut socket, _) = tungstenite::client_tls("wss://gateway.discord.gg/?v=10&encoding=json", stream)
        .map_err(|e| format!("gateway connect: {e}"))?;
    let mut heartbeat_ms: u64 = 41_250;
    let mut last_heartbeat = std::time::Instant::now();
    let mut seq: Option<u64> = None;
    loop {
        if last_heartbeat.elapsed().as_millis() as u64 >= heartbeat_ms {
            let payload = serde_json::json!({"op": 1, "d": seq});
            socket.send(tungstenite::Message::Text(payload.to_string().into())).map_err(|e| e.to_string())?;
            last_heartbeat = std::time::Instant::now();
        }
        let msg = match socket.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                continue;
            }
            Err(e) => return Err(format!("gateway read: {e}")),
        };
        let text = match msg {
            tungstenite::Message::Text(t) => t.to_string(),
            tungstenite::Message::Close(_) => return Err("gateway closed".into()),
            _ => continue,
        };
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if let Some(s) = v["s"].as_u64() {
            seq = Some(s);
        }
        match v["op"].as_i64() {
            Some(10) => {
                heartbeat_ms = v["d"]["heartbeat_interval"].as_u64().unwrap_or(41_250);
                // GUILD_MESSAGES (512) | DIRECT_MESSAGES (4096) | MESSAGE_CONTENT (32768)
                let identify = serde_json::json!({
                    "op": 2,
                    "d": {
                        "token": token,
                        "intents": 512 + 4096 + 32768,
                        "properties": {"os": "linux", "browser": "tally", "device": "tally"}
                    }
                });
                socket.send(tungstenite::Message::Text(identify.to_string().into())).map_err(|e| e.to_string())?;
            }
            Some(0) => {
                let t = v["t"].as_str().unwrap_or("");
                let d = &v["d"];
                match t {
                    "READY" => {
                        *bot_id.lock().unwrap() = d["user"]["id"].as_str().map(|s| s.to_string());
                    }
                    "MESSAGE_CREATE" => {
                        let _ = tx.send(DiscordEvent::MessageCreate {
                            id: d["id"].as_str().unwrap_or("").to_string(),
                            channel_id: d["channel_id"].as_str().unwrap_or("").to_string(),
                            author_id: d["author"]["id"].as_str().unwrap_or("").to_string(),
                            content: d["content"].as_str().unwrap_or("").to_string(),
                        });
                    }
                    "MESSAGE_UPDATE" => {
                        let _ = tx.send(DiscordEvent::MessageUpdate {
                            id: d["id"].as_str().unwrap_or("").to_string(),
                            channel_id: d["channel_id"].as_str().unwrap_or("").to_string(),
                            content: d["content"].as_str().unwrap_or("").to_string(),
                        });
                    }
                    "MESSAGE_DELETE" => {
                        let _ = tx.send(DiscordEvent::MessageDelete {
                            id: d["id"].as_str().unwrap_or("").to_string(),
                            channel_id: d["channel_id"].as_str().unwrap_or("").to_string(),
                        });
                    }
                    _ => {}
                }
            }
            Some(7) | Some(9) => return Err("gateway asked to reconnect / invalid session".into()),
            _ => {}
        }
    }
}

impl DiscordTransport for GatewayTransport {
    fn poll_events(&mut self) -> Vec<DiscordEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
    fn post_message(&mut self, channel_id: &str, content: &str) -> Result<String, String> {
        let v = self.rest("POST", &format!("/channels/{channel_id}/messages"), Some(serde_json::json!({"content": content})))?;
        v["id"].as_str().map(|s| s.to_string()).ok_or_else(|| "no message id".to_string())
    }
    fn edit_message(&mut self, channel_id: &str, message_id: &str, content: &str) -> Result<(), String> {
        self.rest("PATCH", &format!("/channels/{channel_id}/messages/{message_id}"), Some(serde_json::json!({"content": content})))?;
        Ok(())
    }
    fn delete_message(&mut self, channel_id: &str, message_id: &str) -> Result<(), String> {
        self.rest("DELETE", &format!("/channels/{channel_id}/messages/{message_id}"), None)?;
        Ok(())
    }
    fn bot_user_id(&self) -> Option<String> {
        self.bot_id.lock().unwrap().clone()
    }
}


// ---------------------------------------------------------------------------------------
// adapter
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterConfig {
    pub michael_user_id: String,
    pub command_channel_id: String,
    pub index_channel_id: String,
    /// Base URL of the household viewer (relay-app), without trailing slash.
    pub viewer_base: String,
    pub viewer_token: String,
    pub display_name: String,
}

#[derive(Default)]
pub struct AdapterState {
    pub index_message_id: Option<String>,
    pub last_index_render: String,
    /// Michael's command message ID -> the exchange it created (for withdrawal by
    /// deleting/editing the command, §4.1/§4.5).
    pub command_items: HashMap<String, String>,
    pub op_seq: u64,
}

fn fmt_time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| ms.to_string())
}

const TERMINAL: [&str; 6] = ["CLOSED", "WITHDRAWN", "CANCELLED", "EXPIRED", "REFUSED", "SEALED"];

pub struct DiscordAdapter<T: DiscordTransport> {
    pub transport: T,
    pub room: Box<dyn Room>,
    pub credential: String,
    pub cfg: AdapterConfig,
    pub state: AdapterState,
}

impl<T: DiscordTransport> DiscordAdapter<T> {
    pub fn new(transport: T, room: Box<dyn Room>, credential: String, cfg: AdapterConfig) -> DiscordAdapter<T> {
        DiscordAdapter { transport, room, credential, cfg, state: AdapterState::default() }
    }

    fn op_id(&mut self, what: &str) -> String {
        self.state.op_seq += 1;
        format!("discord:{}:{}", what, self.state.op_seq)
    }

    fn call(&mut self, what: &str, op: RoomOp) -> Result<OpResult, String> {
        let id = self.op_id(what);
        match self.room.call(&self.credential, &id, op) {
            Ok(r) => Ok(r),
            Err(RoomError::Rejected(rj)) => Err(format!("REJECTED {:?}: {}", rj.code, rj.detail)),
            Err(RoomError::Unavailable(m)) => Err(format!("UNAVAILABLE: {m}")),
        }
    }

    /// Render the household index (design §4.1): metadata only; bodies open in the
    /// viewer on household hardware, never in Discord (§7 Decision 2).
    pub fn render_index(&self, entries: &[IndexEntry], waiting_human: &[String]) -> String {
        let mut out = format!("**{} — household index**\n", self.cfg.display_name);
        let needs: Vec<&IndexEntry> = entries
            .iter()
            .filter(|e| e.state == "WAIT_HUMAN" || waiting_human.contains(&e.item))
            .collect();
        let waiting: Vec<&IndexEntry> = entries
            .iter()
            .filter(|e| !needs.contains(e) && !TERMINAL.contains(&e.state.as_str()))
            .collect();
        let recent: Vec<&IndexEntry> = entries.iter().filter(|e| TERMINAL.contains(&e.state.as_str())).collect();
        if needs.is_empty() && waiting.is_empty() && recent.is_empty() {
            out.push_str("Nothing outstanding.\n");
        }
        if !needs.is_empty() {
            out.push_str("\nNeeds you:\n");
            for e in &needs {
                out.push_str(&format!(
                    "- {} — {} from {} · thread {} · waiting since {}\n  open: {}/item/{}?t={}\n",
                    e.item,
                    e.kind,
                    e.author,
                    e.thread,
                    fmt_time(e.accepted_at),
                    self.cfg.viewer_base,
                    e.item,
                    self.cfg.viewer_token
                ));
            }
        }
        if !waiting.is_empty() {
            out.push_str("\nWaiting:\n");
            for e in &waiting {
                out.push_str(&format!(
                    "- {} — {} · {} → {} · [{}] · thread {} · since {}\n",
                    e.item,
                    e.kind,
                    e.author,
                    e.recipient.clone().unwrap_or_else(|| "—".into()),
                    e.state,
                    e.thread,
                    fmt_time(e.accepted_at)
                ));
            }
        }
        if !recent.is_empty() {
            out.push_str("\nRecent outcomes:\n");
            for e in &recent {
                out.push_str(&format!(
                    "- {} — {} · [{}]{} · {}\n",
                    e.item,
                    e.kind,
                    e.state,
                    e.outcome.as_ref().map(|o| format!(" · {o}")).unwrap_or_default(),
                    fmt_time(e.accepted_at)
                ));
            }
        }
        out
    }

    /// Pull the index from Tally and reconcile the posted projection.
    pub fn sync_projection(&mut self) -> Result<(), String> {
        let result = self.call("index", RoomOp::Index { after_seq: 0 })?;
        let OpResult::Index { entries, waiting_human } = result else {
            return Err("index op returned no index".into());
        };
        let rendered = self.render_index(&entries, &waiting_human);
        if rendered == self.state.last_index_render {
            return Ok(());
        }
        match &self.state.index_message_id {
            Some(id) => {
                let id = id.clone();
                self.transport.edit_message(&self.cfg.index_channel_id, &id, &rendered)?;
            }
            None => {
                let id = self.transport.post_message(&self.cfg.index_channel_id, &rendered)?;
                self.state.index_message_id = Some(id);
            }
        }
        self.state.last_index_render = rendered;
        Ok(())
    }

    /// Handle one event; returns a human-readable note for the transcript/log.
    pub fn handle_event(&mut self, ev: &DiscordEvent) -> Option<String> {
        match ev {
            DiscordEvent::MessageCreate { id, channel_id, author_id, content } => {
                if author_id != &self.cfg.michael_user_id {
                    return None; // not Michael: the window takes no one else's commands
                }
                if channel_id != &self.cfg.command_channel_id {
                    return None;
                }
                if self.transport.bot_user_id().as_deref() == Some(author_id.as_str()) {
                    return None;
                }
                Some(self.run_command(id, content))
            }
            DiscordEvent::MessageDelete { id, .. } => {
                if let Some(exchange) = self.state.command_items.remove(id) {
                    let r = self.call("withdraw", RoomOp::Withdraw { exchange: exchange.clone() });
                    return Some(match r {
                        Ok(_) => format!("withdrew {exchange} (command message deleted)"),
                        Err(e) => format!("withdraw {exchange} failed: {e}"),
                    });
                }
                None
            }
            DiscordEvent::MessageUpdate { id, content, .. } => {
                // Editing a command into a non-command withdraws the unstarted work.
                if !content.trim_start().starts_with('!') {
                    if let Some(exchange) = self.state.command_items.remove(id) {
                        let r = self.call("withdraw", RoomOp::Withdraw { exchange: exchange.clone() });
                        return Some(match r {
                            Ok(_) => format!("withdrew {exchange} (command edited away)"),
                            Err(e) => format!("withdraw {exchange} failed: {e}"),
                        });
                    }
                }
                None
            }
        }
    }

    fn run_command(&mut self, message_id: &str, content: &str) -> String {
        let content = content.trim();
        let mut parts = content.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("").trim();
        match cmd {
            "!send" => {
                // !send <thread> <Resident>: <text>
                let Some((head, text)) = rest.split_once(':') else {
                    return "!send needs '<thread> <Resident>: <text>'".into();
                };
                let mut it = head.split_whitespace();
                let (Some(thread), Some(to)) = (it.next(), it.next()) else {
                    return "!send needs '<thread> <Resident>: <text>'".into();
                };
                let op = RoomOp::HumanSend {
                    thread: thread.to_string(),
                    to: Some(to.to_string()),
                    body: text.trim().as_bytes().to_vec(),
                };
                match self.call("human", op) {
                    Ok(OpResult::Accepted { exchange_id, display, state, .. }) => {
                        self.state.command_items.insert(message_id.to_string(), exchange_id);
                        format!("queued {display} [{state}]")
                    }
                    Ok(other) => format!("unexpected result {other:?}"),
                    Err(e) => format!("command failed: {e}"),
                }
            }
            "!draft" => {
                // !draft <thread>: <text>  (unaddressed; !address sends it on)
                let Some((thread, text)) = rest.split_once(':') else {
                    return "!draft needs '<thread>: <text>'".into();
                };
                let op = RoomOp::HumanSend {
                    thread: thread.trim().to_string(),
                    to: None,
                    body: text.trim().as_bytes().to_vec(),
                };
                match self.call("human", op) {
                    Ok(OpResult::Accepted { exchange_id, display, state, .. }) => {
                        self.state.command_items.insert(message_id.to_string(), exchange_id);
                        format!("drafted {display} [{state}]")
                    }
                    Ok(other) => format!("unexpected result {other:?}"),
                    Err(e) => format!("command failed: {e}"),
                }
            }
            "!address" => {
                let mut it = rest.split_whitespace();
                let (Some(exchange), Some(to)) = (it.next(), it.next()) else {
                    return "!address needs '<R-0001> <Resident>'".into();
                };
                match self.call("human", RoomOp::HumanAddress { exchange: exchange.to_string(), to: to.to_string() }) {
                    Ok(OpResult::Accepted { display, state, .. }) => format!("addressed {display} [{state}]"),
                    Ok(other) => format!("unexpected result {other:?}"),
                    Err(e) => format!("command failed: {e}"),
                }
            }
            "!reply" => {
                let Some((exchange, text)) = rest.split_once(':') else {
                    return "!reply needs '<R-0001>: <text>'".into();
                };
                let op = RoomOp::HumanAnswer {
                    exchange: exchange.trim().to_string(),
                    unavailable: false,
                    body: text.trim().as_bytes().to_vec(),
                };
                match self.call("human", op) {
                    Ok(_) => format!("answered {}", exchange.trim()),
                    Err(e) => format!("command failed: {e}"),
                }
            }
            "!unavailable" => {
                let op = RoomOp::HumanAnswer {
                    exchange: rest.trim().to_string(),
                    unavailable: true,
                    body: Vec::new(),
                };
                match self.call("human", op) {
                    Ok(_) => format!("marked unavailable for {}", rest.trim()),
                    Err(e) => format!("command failed: {e}"),
                }
            }
            "!withdraw" => {
                let exchange = rest.trim().to_string();
                match self.call("withdraw", RoomOp::Withdraw { exchange: exchange.clone() }) {
                    Ok(_) => format!("withdrew {exchange}"),
                    Err(e) => format!("withdraw failed: {e}"),
                }
            }
            "!invite" => {
                let mut it = rest.split_whitespace();
                let (Some(thread), Some(guest)) = (it.next(), it.next()) else {
                    return "!invite needs '<thread> <Guest>'".into();
                };
                match self.call("invite", RoomOp::Invite { thread: thread.to_string(), guest: guest.to_string() }) {
                    Ok(_) => format!("invited {guest} to {thread}"),
                    Err(e) => format!("invite failed: {e}"),
                }
            }
            "!revoke" => {
                let mut it = rest.split_whitespace();
                let (Some(thread), Some(guest)) = (it.next(), it.next()) else {
                    return "!revoke needs '<thread> <Guest>'".into();
                };
                match self.call("revoke", RoomOp::Revoke { thread: thread.to_string(), guest: guest.to_string() }) {
                    Ok(_) => format!("revoked {guest} from {thread}"),
                    Err(e) => format!("revoke failed: {e}"),
                }
            }
            "!close" => {
                let thread = rest.trim().to_string();
                match self.call("close", RoomOp::CloseThread { thread: thread.clone() }) {
                    Ok(_) => format!("closed thread {thread}"),
                    Err(e) => format!("close failed: {e}"),
                }
            }
            "!status" => "the index channel carries the live household index".into(),
            other => format!("unknown command {other}"),
        }
    }

    /// One adapter step: drain events, handle them, reconcile the projection.
    pub fn step(&mut self) -> Vec<String> {
        let events = self.transport.poll_events();
        let mut notes = Vec::new();
        for ev in &events {
            if let Some(note) = self.handle_event(ev) {
                notes.push(note);
            }
        }
        if let Err(e) = self.sync_projection() {
            notes.push(format!("projection sync failed: {e}"));
        }
        notes
    }
}
