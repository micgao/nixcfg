//! A file mailbox broker for one disposable test resident (design §4.2, §6.1 item 2).
//!
//! ```text
//! <root>/service/staging/   service-only: staged grant files (temp → fsync → rename)
//! <root>/service/archive/   service-only: working files removed from the mailbox at termination
//! <root>/service/gate.sqlite, credential
//! <root>/mailbox/inbox/     resident-visible: installed grant file + designated reply files
//! ```
use relay_core::adapters::{Installed, ResidentMailbox, StagedEvidence};
use relay_core::ids::sha256_hex;
use relay_core::ops::{DeliveryAction, ReplyEvidence, ReplyKind};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct FileMailbox {
    root: PathBuf,
}

fn io<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

fn sync_dir(p: &Path) {
    if let Ok(d) = File::open(p) {
        let _ = d.sync_all();
    }
}

impl FileMailbox {
    pub fn open(root: &Path) -> Result<Self, String> {
        for d in ["service/staging", "service/archive", "mailbox/inbox"] {
            fs::create_dir_all(root.join(d)).map_err(io("mailbox layout"))?;
        }
        Ok(FileMailbox { root: root.to_path_buf() })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn service_dir(&self) -> PathBuf {
        self.root.join("service")
    }
    fn staging(&self, display: &str) -> PathBuf {
        self.root.join("service/staging").join(format!("{display}.md"))
    }
    fn inbox(&self, name: &str) -> PathBuf {
        self.root.join("mailbox/inbox").join(name)
    }
    /// Files currently visible to the resident (test evidence for isolation).
    pub fn visible_files(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.root.join("mailbox/inbox"))
            .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }
    fn reply_name(display: &str, kind: ReplyKind) -> String {
        match kind {
            ReplyKind::Done => format!("{display}.done.md"),
            ReplyKind::Unfinished => format!("{display}.unfinished.md"),
            ReplyKind::Ordinary => format!("{display}.reply.md"),
        }
    }
    fn atomic_write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
        let tmp = dir.join(format!(".{name}.tmp"));
        let mut f = File::create(&tmp).map_err(io("create temp"))?;
        f.write_all(bytes).map_err(io("write temp"))?;
        f.sync_all().map_err(io("flush temp"))?;
        fs::rename(&tmp, dir.join(name)).map_err(io("atomic rename"))?;
        sync_dir(dir);
        Ok(())
    }
}

impl ResidentMailbox for FileMailbox {
    fn stage(&self, action: &DeliveryAction) -> Result<StagedEvidence, String> {
        let m = action.material.as_ref().ok_or("deliver action without material")?;
        let dir = self.root.join("service/staging");
        let name = format!("{}.md", action.grant_display);
        Self::atomic_write(&dir, &name, &m.bytes)?;
        let back = fs::read(dir.join(&name)).map_err(io("read back staged file"))?;
        let ev = StagedEvidence {
            file_sha256: sha256_hex(&back),
            body_sha256: sha256_hex(back.get(m.body_offset..).unwrap_or_default()),
            staged_ref: format!("service/staging/{name}"),
        };
        if ev.file_sha256 != m.file_sha256 || ev.body_sha256 != m.body_sha256 {
            return Err(format!("staged digests differ from material: {ev:?}"));
        }
        Ok(ev)
    }

    fn install(&self, display: &str, body_offset: usize) -> Result<Installed, String> {
        let name = format!("{display}.md");
        let dest = self.inbox(&name);
        fs::rename(self.staging(display), &dest).map_err(io("install staged file"))?;
        sync_dir(&self.root.join("mailbox/inbox"));
        let back = fs::read(&dest).map_err(io("read back installed file"))?;
        Ok(Installed {
            installation_ref: format!("mailbox/inbox/{name}"),
            file_sha256: sha256_hex(&back),
            body_sha256: sha256_hex(back.get(body_offset..).unwrap_or_default()),
        })
    }

    fn read_installed(&self, display: &str) -> Result<Vec<u8>, String> {
        fs::read(self.inbox(&format!("{display}.md"))).map_err(io("read letter"))
    }

    fn write_reply(&self, display: &str, kind: ReplyKind, bytes: &[u8]) -> Result<(), String> {
        Self::atomic_write(&self.root.join("mailbox/inbox"), &Self::reply_name(display, kind), bytes)
    }

    fn collect_reply(&self, display: &str) -> Result<Option<ReplyEvidence>, String> {
        for kind in [ReplyKind::Done, ReplyKind::Unfinished, ReplyKind::Ordinary] {
            let name = Self::reply_name(display, kind);
            if let Ok(bytes) = fs::read(self.inbox(&name)) {
                return Ok(Some(ReplyEvidence { kind, sha256: sha256_hex(&bytes), bytes, file_ref: format!("mailbox/inbox/{name}") }));
            }
        }
        Ok(None)
    }

    fn archive(&self, display: &str) -> Result<(), String> {
        let dest = self.root.join("service/archive").join(display);
        fs::create_dir_all(&dest).map_err(io("archive dir"))?;
        let prefix = format!("{display}.");
        for e in fs::read_dir(self.root.join("mailbox/inbox")).map_err(io("list inbox"))?.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(&prefix) {
                fs::rename(e.path(), dest.join(&n)).map_err(io("archive working file"))?;
            }
        }
        sync_dir(&self.root.join("mailbox/inbox"));
        Ok(())
    }

    fn discard_staged(&self, display: &str) -> Result<(), String> {
        let p = self.staging(display);
        if p.exists() {
            fs::remove_file(p).map_err(io("discard staged"))?;
        }
        Ok(())
    }
}
