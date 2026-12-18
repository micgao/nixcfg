use relay_core::ops::{OpResult, Rejection, RoomError, RoomOp};
use relay_core::Room;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct WireResponse {
    ok: bool,
    result: Option<OpResult>,
    rejection: Option<Rejection>,
    error: Option<String>,
}

pub struct HttpRoom {
    url: String,
    agent: ureq::Agent,
}

impl HttpRoom {
    pub fn new(url: &str) -> HttpRoom {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(35))
            .build();
        HttpRoom { url: url.trim_end_matches('/').to_string(), agent }
    }
}

impl Room for HttpRoom {
    fn call(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError> {
        let body = serde_json::json!({ "credential": credential, "op_id": op_id, "op": op });
        let resp = self
            .agent
            .post(&format!("{}/room", self.url))
            .send_json(body)
            .map_err(|e| RoomError::Unavailable(format!("room transport: {e}")))?;
        let wire: WireResponse = resp
            .into_json()
            .map_err(|e| RoomError::Unavailable(format!("room response: {e}")))?;
        if let Some(rj) = wire.rejection {
            return Err(RoomError::Rejected(rj));
        }
        if wire.ok {
            return wire.result.ok_or_else(|| RoomError::Unavailable("room returned ok without a result".into()));
        }
        Err(RoomError::Unavailable(wire.error.unwrap_or_else(|| "room unavailable".into())))
    }
}
