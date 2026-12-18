use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const WRITER_KEY: &str = "relay/v1/writer";
pub const HEAD_KEY: &str = "relay/v1/head";
pub const HEALTH_KEY: &str = "relay/v1/health";
pub const BATCH_PREFIX: &str = "relay/v1/batch/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WriterBinding {
    pub generation: i64,
    pub owner: String,
    pub since: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Head {
    pub seq: u64,
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Health {
    pub owner: String,
    pub generation: i64,
    pub ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub seq: u64,
    pub gen: i64,
    pub kind: String,
    pub actor: Option<String>,
    pub op_id: Option<String>,
    pub op: Option<serde_json::Value>,
    pub system: Option<serde_json::Value>,
    pub now: i64,
    pub digest: String,
}

impl Record {
    pub fn canonical(&self) -> Vec<u8> {
        let v = serde_json::json!({
            "gen": self.gen, "kind": self.kind, "actor": self.actor,
            "op_id": self.op_id, "op": self.op, "system": self.system, "now": self.now,
        });
        serde_json::to_vec(&v).expect("record canonical form")
    }
    pub fn compute_digest(&self, prev_digest: &str) -> String {
        let mut h = Sha256::new();
        h.update(prev_digest.as_bytes());
        h.update(self.canonical());
        hex::encode(h.finalize())
    }
    pub fn seed(&self) -> Vec<u8> {
        format!("{}:{}", self.seq, self.digest).into_bytes()
    }
}

#[derive(Debug)]
pub enum JournalError {
    Fenced { writer: Option<WriterBinding>, head: Option<Head> },
    Unavailable(String),
    Corrupt(String),
}

impl std::fmt::Display for JournalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JournalError::Fenced { writer, head } => {
                write!(f, "fenced: writer={writer:?} head={head:?}")
            }
            JournalError::Unavailable(e) => write!(f, "journal unavailable: {e}"),
            JournalError::Corrupt(e) => write!(f, "journal corrupt: {e}"),
        }
    }
}
impl std::error::Error for JournalError {}

pub type JResult<T> = Result<T, JournalError>;

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}
fn unb64(s: &str) -> JResult<Vec<u8>> {
    B64.decode(s.as_bytes()).map_err(|e| JournalError::Corrupt(format!("base64: {e}")))
}

pub struct Etcd {
    endpoints: Vec<String>,
    agent: ureq::Agent,
}

impl Etcd {
    pub fn new(endpoints: Vec<String>) -> Etcd {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(10))
            .build();
        Etcd { endpoints, agent }
    }

    fn post(&self, path: &str, body: serde_json::Value) -> JResult<serde_json::Value> {
        let mut last = String::new();
        for ep in &self.endpoints {
            let url = format!("{}{}", ep.trim_end_matches('/'), path);
            match self.agent.post(&url).send_json(body.clone()) {
                Ok(resp) => match resp.into_json::<serde_json::Value>() {
                    Ok(v) => {
                        if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                            return Err(JournalError::Unavailable(format!("etcd error: {err}")));
                        }
                        return Ok(v);
                    }
                    Err(e) => last = format!("{url}: bad json: {e}"),
                },
                Err(e) => last = format!("{url}: {e}"),
            }
        }
        Err(JournalError::Unavailable(last))
    }

    pub fn get(&self, key: &str) -> JResult<Option<(Vec<u8>, i64)>> {
        let v = self.post("/v3/kv/range", serde_json::json!({
            "key": b64(key.as_bytes()), "limit": 1,
        }))?;
        let kvs = v.get("kvs").and_then(|k| k.as_array());
        match kvs.and_then(|k| k.first()) {
            None => Ok(None),
            Some(kv) => {
                let val = kv.get("value").and_then(|x| x.as_str()).unwrap_or("");
                let rev = kv.get("mod_revision").and_then(|x| x.as_str())
                    .and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                Ok(Some((unb64(val)?, rev)))
            }
        }
    }

    pub fn put(&self, key: &str, value: &[u8]) -> JResult<()> {
        self.post("/v3/kv/put", serde_json::json!({
            "key": b64(key.as_bytes()), "value": b64(value),
        }))?;
        Ok(())
    }

    pub fn get_prefix(&self, prefix: &str, limit: i64) -> JResult<Vec<(Vec<u8>, Vec<u8>)>> {
        self.get_from(prefix, prefix, limit)
    }

    pub fn get_from(&self, from_key: &str, prefix: &str, limit: i64) -> JResult<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut end = prefix.as_bytes().to_vec();
        if let Some(last) = end.last_mut() {
            *last += 1;
        }
        let v = self.post("/v3/kv/range", serde_json::json!({
            "key": b64(from_key.as_bytes()), "range_end": b64(&end),
            "limit": limit, "sort_order": "ASCEND", "sort_target": "KEY",
        }))?;
        let mut out = Vec::new();
        if let Some(kvs) = v.get("kvs").and_then(|k| k.as_array()) {
            for kv in kvs {
                let k = unb64(kv.get("key").and_then(|x| x.as_str()).unwrap_or(""))?;
                let val = unb64(kv.get("value").and_then(|x| x.as_str()).unwrap_or(""))?;
                out.push((k, val));
            }
        }
        Ok(out)
    }

    pub fn txn(&self, compares: &[(&str, Option<&[u8]>)], puts: &[(&str, &[u8])]) -> JResult<bool> {
        let compare: Vec<serde_json::Value> = compares
            .iter()
            .map(|(k, expected)| match expected {
                Some(v) => serde_json::json!({
                    "target": "VALUE", "result": "EQUAL", "key": b64(k.as_bytes()),
                    "value": b64(v),
                }),
                None => serde_json::json!({
                    "target": "CREATE", "result": "EQUAL", "key": b64(k.as_bytes()),
                    "create_revision": "0",
                }),
            })
            .collect();
        let success: Vec<serde_json::Value> = puts
            .iter()
            .map(|(k, v)| serde_json::json!({
                "request_put": { "key": b64(k.as_bytes()), "value": b64(v) }
            }))
            .collect();
        let v = self.post("/v3/kv/txn", serde_json::json!({
            "compare": compare, "success": success, "failure": [],
        }))?;
        Ok(v.get("succeeded").and_then(|s| s.as_bool()).unwrap_or(false))
    }
}

fn parse<T: for<'de> Deserialize<'de>>(raw: Option<(Vec<u8>, i64)>) -> JResult<Option<T>> {
    match raw {
        None => Ok(None),
        Some((bytes, _)) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| JournalError::Corrupt(format!("stored value: {e}"))),
    }
}

fn batch_key(seq: u64) -> String {
    format!("{BATCH_PREFIX}{seq:020}")
}

pub struct Journal {
    etcd: Etcd,
}

impl Journal {
    pub fn new(endpoints: Vec<String>) -> Journal {
        Journal { etcd: Etcd::new(endpoints) }
    }
    pub fn etcd(&self) -> &Etcd {
        &self.etcd
    }

    pub fn writer(&self) -> JResult<Option<WriterBinding>> {
        parse(self.etcd.get(WRITER_KEY)?)
    }
    pub fn head(&self) -> JResult<Option<Head>> {
        parse(self.etcd.get(HEAD_KEY)?)
    }
    pub fn health(&self) -> JResult<Option<Health>> {
        parse(self.etcd.get(HEALTH_KEY)?)
    }

    pub fn bootstrap_writer(&self, binding: &WriterBinding) -> JResult<bool> {
        let wb = serde_json::to_vec(binding).expect("binding serialises");
        let head = serde_json::to_vec(&Head { seq: 0, digest: String::new() }).expect("head serialises");
        self.etcd.txn(
            &[(WRITER_KEY, None), (HEAD_KEY, None)],
            &[(WRITER_KEY, &wb), (HEAD_KEY, &head)],
        )
    }

    pub fn append(
        &self,
        expect_writer: &WriterBinding,
        expect_head: &Head,
        mut record: Record,
    ) -> JResult<Record> {
        record.seq = expect_head.seq + 1;
        record.gen = expect_writer.generation;
        record.digest = record.compute_digest(&expect_head.digest);
        let wb = serde_json::to_vec(expect_writer).expect("binding serialises");
        let hb = serde_json::to_vec(expect_head).expect("head serialises");
        let new_head = Head { seq: record.seq, digest: record.digest.clone() };
        let nhb = serde_json::to_vec(&new_head).expect("head serialises");
        let rb = serde_json::to_vec(&record).expect("record serialises");
        let key = batch_key(record.seq);
        let ok = self.etcd.txn(
            &[(WRITER_KEY, Some(&wb)), (HEAD_KEY, Some(&hb))],
            &[(key.as_str(), &rb), (HEAD_KEY, &nhb)],
        )?;
        if ok {
            Ok(record)
        } else {
            Err(JournalError::Fenced { writer: self.writer()?, head: self.head()? })
        }
    }

    pub fn read_after(&self, after: u64, limit: i64) -> JResult<Vec<Record>> {
        let raw = self.etcd.get_from(&batch_key(after.saturating_add(1)), BATCH_PREFIX, limit)?;
        let mut out = Vec::new();
        for (_k, v) in raw {
            let rec: Record = serde_json::from_slice(&v)
                .map_err(|e| JournalError::Corrupt(format!("batch record: {e}")))?;
            if rec.seq > after {
                out.push(rec);
            }
            if out.len() >= limit as usize {
                break;
            }
        }
        out.sort_by_key(|r| r.seq);
        Ok(out)
    }

    pub fn put_health(&self, expect_writer: &WriterBinding, health: &Health) -> JResult<bool> {
        let wb = serde_json::to_vec(expect_writer).expect("binding serialises");
        let hb = serde_json::to_vec(health).expect("health serialises");
        self.etcd.txn(&[(WRITER_KEY, Some(&wb))], &[(HEALTH_KEY, &hb)])
    }

    pub fn takeover(
        &self,
        expect_writer: &WriterBinding,
        expect_health: &Health,
        new_binding: &WriterBinding,
    ) -> JResult<bool> {
        let wb = serde_json::to_vec(expect_writer).expect("binding serialises");
        let hb = serde_json::to_vec(expect_health).expect("health serialises");
        let nb = serde_json::to_vec(new_binding).expect("binding serialises");
        let nh = serde_json::to_vec(&Health {
            owner: new_binding.owner.clone(),
            generation: new_binding.generation,
            ts: new_binding.since,
        })
        .expect("health serialises");
        self.etcd.txn(
            &[(WRITER_KEY, Some(&wb)), (HEALTH_KEY, Some(&hb))],
            &[(WRITER_KEY, &nb), (HEALTH_KEY, &nh)],
        )
    }
}
