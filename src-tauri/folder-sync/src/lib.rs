//! Encrypted private folders. Only the desktop application instantiates this client.
mod conflicts;
mod crypto;
pub use conflicts::Resolution;
mod deletions;
mod engine;
mod library;
mod local_key;
mod members;
mod monitor;
pub use monitor::Monitor;
mod recovery;
mod schedule;
pub use members::{Member, PendingInvite};
pub use schedule::{Plan, Progress};
mod files;
mod history;
pub use history::Version;
mod transfer;
pub use deletions::Review;
pub use engine::Report;
pub use files::{Inspection, Issue};
const MAX_FILES: usize = 10_000;
const MAX_BYTES: u64 = 100_000_000;
mod http;
use http::Endpoint;

use anyhow::{anyhow, bail, ensure, Result};
use crypto::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use x25519_dalek::{PublicKey, StaticSecret};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("valid system clock")
        .as_secs() as i64
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    One,
    Two,
}
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Two => "two",
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Device {
    seed: [u8; 32],
    receiver: [u8; 32],
}
impl Device {
    fn new() -> Result<Self> {
        Ok(Self {
            seed: random()?,
            receiver: random()?,
        })
    }
    fn address(&self) -> String {
        enc(PublicKey::from(&StaticSecret::from(self.receiver)).as_bytes())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Space {
    pub sid: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub mode: Mode,
    pub manager: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Bundle {
    name: String,
    keys: BTreeMap<i64, String>,
}
#[derive(Serialize, Deserialize)]
struct Record {
    root_id: Option<String>,
    info: Space,
    owner: String,
    admin: Option<[u8; 32]>,
    device: Device,
    bundle: Bundle,
    notes: BTreeMap<String, String>,
}
#[derive(Serialize)]
pub struct Invitation {
    pub link: String,
    pub code: String,
    pub expires: i64,
    pub iid: String,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Status {
    pub mode: Mode,
    pub owner: String,
    pub epoch: i64,
    pub acl: i64,
    pub head: i64,
    pub manager: bool,
    pub pending: bool,
    #[serde(default)]
    pub devices: Vec<Member>,
    #[serde(default)]
    pub invites: Vec<PendingInvite>,
    #[serde(skip_serializing)]
    package: Option<Value>,
    pub bytes: u64,
    pub files: u32,
}
type Recycle = dyn Fn(&Path) -> Result<()> + Send + Sync;
pub struct FolderSync {
    running: std::sync::Mutex<BTreeMap<String, schedule::Transfer>>,
    notify: Option<Box<dyn Fn(Progress) + Send + Sync>>,
    plans: std::sync::Mutex<()>,
    bindings: std::sync::Mutex<()>,
    membership_locks: std::sync::Mutex<BTreeMap<String, std::sync::Arc<std::sync::Mutex<()>>>>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    db: PathBuf,
    local: [u8; 32],
    relay: http::Relay,
    recycle: Box<Recycle>,
}
impl FolderSync {
    pub fn open(home: &Path, local: [u8; 32], origin: &str) -> Result<Self> {
        Self::open_with(home, origin, |_| Ok(local))
    }

    pub fn open_local(
        home: &Path,
        keys: &Path,
        origin: &str,
        legacy: impl FnOnce() -> Result<[u8; 32]>,
    ) -> Result<Self> {
        Self::open_with(home, origin, |db| local_key::load(db, keys, legacy))
    }

    fn open_with(
        home: &Path,
        origin: &str,
        load_key: impl FnOnce(&mut Connection) -> Result<[u8; 32]>,
    ) -> Result<Self> {
        let dir = home.join("private-sync");
        fs::create_dir_all(&dir)?;
        let db = dir.join("folders.sqlite");
        let mut connection = Connection::open(&db)?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS spaces(sid TEXT PRIMARY KEY, record BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS archives(sid TEXT PRIMARY KEY,data BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS plans(sid TEXT PRIMARY KEY,data BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS intents(k TEXT PRIMARY KEY, stamp INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS chunks(sid TEXT NOT NULL,oid TEXT NOT NULL,part INTEGER NOT NULL,stamp INTEGER NOT NULL,data BLOB NOT NULL,done INTEGER NOT NULL, PRIMARY KEY(sid,oid,part));
CREATE TABLE IF NOT EXISTS manifests(sid TEXT PRIMARY KEY, data BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS tracked(sid TEXT,eid TEXT,record BLOB NOT NULL,PRIMARY KEY(sid,eid));
CREATE TABLE IF NOT EXISTS copies(sid TEXT NOT NULL,cid TEXT NOT NULL,eid TEXT NOT NULL,kind TEXT NOT NULL,stamp INTEGER NOT NULL,meta BLOB NOT NULL,body BLOB NOT NULL,PRIMARY KEY(sid,cid));
CREATE INDEX IF NOT EXISTS copies_space ON copies(sid,eid,kind);",
        )?;
        let local = load_key(&mut connection)?;
        drop(connection);
        let service = Self {
            running: Default::default(),
            notify: None,
            plans: std::sync::Mutex::new(()),
            bindings: Default::default(),
            membership_locks: Default::default(),
            clock: Box::new(now),
            db,
            local,
            relay: http::Relay::open(origin)?,
            recycle: Box::new(|path| trash::delete(path).map_err(|_| anyhow!("trash_failed"))),
        };
        service.cleanup()?;
        Ok(service)
    }
    #[cfg(debug_assertions)]
    pub fn with_trash(
        mut self,
        recycle: impl Fn(&Path) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.recycle = Box::new(recycle);
        self
    }
    fn conn(&self) -> Result<Connection> {
        Ok(Connection::open(&self.db)?)
    }
    // Serialize edits to a space's device identity, grants, key bundle and private notes.
    // Transfers never hold this lock while uploading or downloading files.
    fn membership(&self, sid: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
        let mut locks = self.membership_locks.lock().unwrap();
        locks.retain(|_, lock| std::sync::Arc::strong_count(lock) > 1);
        locks.entry(sid.to_owned()).or_default().clone()
    }
    fn save(&self, record: &Record) -> Result<Space> {
        let sid = &record.info.sid;
        let raw = seal(
            &self.local,
            &format!("space/{sid}"),
            &serde_json::to_vec(record)?,
        )?;
        self.conn()?.execute("INSERT INTO spaces VALUES (?1,?2) ON CONFLICT(sid) DO UPDATE SET record=excluded.record",params![sid,raw])?;
        Ok(record.info.clone())
    }
    fn read(&self, sid: &str) -> Result<Record> {
        let data: Vec<u8> = self
            .conn()?
            .query_row("SELECT record FROM spaces WHERE sid=?1", [sid], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(|| anyhow!("not_joined"))?;
        Ok(serde_json::from_slice(&unseal(
            &self.local,
            &format!("space/{sid}"),
            &data,
        )?)?)
    }
    fn intent<T: Serialize + serde::de::DeserializeOwned>(
        &self,
        k: &str,
        build: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let mut db = self.conn()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Option<Vec<u8>> = tx
            .query_row("SELECT data FROM intents WHERE k=?", [k], |row| row.get(0))
            .optional()?;
        if let Some(blob) = old {
            return Ok(serde_json::from_slice(&unseal(&self.local, k, &blob)?)?);
        }
        let value = build()?;
        let data = seal(&self.local, k, &serde_json::to_vec(&value)?)?;
        tx.execute(
            "INSERT INTO intents(k,stamp,data) VALUES (?,?,?)",
            params![k, (self.clock)(), data],
        )?;
        tx.commit()?;
        Ok(value)
    }
    fn forget(&self, k: &str) -> Result<()> {
        self.conn()?.execute("DELETE FROM intents WHERE k=?", [k])?;
        Ok(())
    }
    pub fn spaces(&self) -> Result<Vec<Space>> {
        let db = self.conn()?;
        let mut stmt = db.prepare("SELECT sid FROM spaces ORDER BY rowid")?;
        let list = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        list.into_iter().map(|s| Ok(self.read(&s)?.info)).collect()
    }
    pub fn create(&self, root: &Path, mode: Mode) -> Result<Space> {
        let _binding = self.bindings.lock().unwrap();
        let pre = self.inspect(root)?;
        ensure!(pre.files <= MAX_FILES, "file_quota");
        ensure!(pre.bytes <= MAX_BYTES, "space_quota");
        let path = root.canonicalize()?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("invalid_folder"))?
            .to_string();
        let root_id = files::identity(&path)?;
        let identity = digest(serde_json::to_vec(&(&path, &root_id, mode))?);
        let pending = format!("create/{}", enc(derive(&self.local, "create", &identity)));
        let (admin, device, key, op) = self.intent(&pending, || {
            Ok((random::<32>()?, Device::new()?, random::<32>()?, id()?))
        })?;
        let owner = public(&admin);
        let sid = space_id(&owner)?;
        let address = device.address();
        let cert = signature(
            &admin,
            &[
                "owner",
                &sid,
                mode.label(),
                &public(&device.seed),
                &address,
                "1",
            ],
        );
        let record = Record {
            root_id: Some(root_id),
            info: Space {
                sid: sid.clone(),
                name: name.clone(),
                path: Some(path),
                mode,
                manager: true,
            },
            admin: Some(admin),
            owner,
            device,
            bundle: Bundle {
                name,
                keys: BTreeMap::from([(1, enc(key))]),
            },
            notes: BTreeMap::new(),
        };
        self.relay.call(
            &sid,
            &record.device,
            Some(&admin),
            Endpoint::Create,
            &op,
            json!({"owner":record.owner,"mode":mode,"box":address,"cert":cert}),
        )?;
        let space = self.save(&record)?;
        self.forget(&pending)?;
        Ok(space)
    }
    fn current_status(&self, sid: &str) -> Result<Status> {
        let mut record = self.read(sid)?;
        let out = self.relay.call(
            sid,
            &record.device,
            None,
            Endpoint::Sync,
            &id()?,
            json!({"op":"status"}),
        )?;
        let mut status: Status = serde_json::from_value(out)?;
        ensure!(
            status.owner == record.owner
                && status.mode == record.info.mode
                && status.manager == record.info.manager,
            "invalid_proof"
        );
        self.accept_members(&mut record, &mut status)?;
        Ok(status)
    }
    pub fn invite(&self, sid: &str, ttl: i64, note: &str) -> Result<Invitation> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let status = self.status_locked(sid)?;
        let mut record = self.read(sid)?;
        let admin = record.admin.ok_or_else(|| anyhow!("owner_required"))?;
        ensure!(note.chars().count() <= 120, "invalid_note");
        let (invite, code) = Ticket::issue(sid)?;
        let ticket = public(&invite.signing);
        let wrap = seal(
            &invite.wrap,
            &format!("invite/{sid}/{}", invite.iid),
            &serde_json::to_vec(&record.bundle)?,
        )?;
        let sig = signature(
            &admin,
            &[
                "invite",
                sid,
                status.mode.label(),
                &invite.iid,
                &ticket,
                &status.epoch.to_string(),
                &ttl.to_string(),
                &digest(&wrap),
            ],
        );
        let out=self.relay.call(sid,&record.device,Some(&admin),Endpoint::Manage(status.acl),&id()?,json!({
 "op":"invite","iid":invite.iid,"verifier":digest(invite.proof),"ticket":ticket,"epoch":status.epoch,"ttl":ttl,"wrap":enc(wrap),"sig":sig
 }))?;
        record
            .notes
            .insert(invite.iid.clone(), note.trim().to_string());
        self.save(&record)?;
        Ok(Invitation {
            link: format!("https://sag.wiki/s/{sid}"),
            code,
            expires: out["expires"]
                .as_i64()
                .ok_or_else(|| anyhow!("relay_response"))?,
            iid: invite.iid,
        })
    }
    pub fn join(&self, link: &str, code: &str) -> Result<Space> {
        let sid = link
            .trim()
            .strip_prefix("https://sag.wiki/s/")
            .ok_or_else(|| anyhow!("invalid_invite"))?;
        ensure!(dec(sid)?.len() == 16, "invalid_invite");
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        ensure!(
            !self.spaces()?.iter().any(|s| s.sid == sid),
            "already_joined"
        );
        let invite = Ticket::parse(sid, code)?;
        let k = format!("join/{sid}/{}", invite.iid);
        let (device, claim) = self.intent(&k, || Ok((Device::new()?, id()?)))?;
        let address = device.address();
        let dev = public(&device.seed);
        let bind = signature(
            &invite.signing,
            &["join", sid, &invite.iid, &dev, &address, &claim],
        );
        let out=self.relay.call(sid,&device,None,Endpoint::Join,&claim,json!({"iid":invite.iid,"proof":enc(invite.proof),"box":address,"claim":claim,"bind":bind}))?;
        let owner = field(&out, "owner")?;
        ensure!(
            space_id(owner)? == sid && out["device"] == dev,
            "invalid_proof"
        );
        let mode: Mode = serde_json::from_value(out["mode"].clone())?;
        let epoch = out["epoch"]
            .as_i64()
            .ok_or_else(|| anyhow!("invalid_proof"))?;
        let envelope = dec(field(&out, "wrap")?)?;
        let cert = &out["cert"];
        ensure!(
            cert["bind"] == bind
                && cert["claim"] == claim
                && cert["iid"] == invite.iid
                && cert["ticket"] == public(&invite.signing)
                && cert["epoch"] == epoch
                && cert["digest"] == digest(&envelope),
            "invalid_proof"
        );
        verify(
            owner,
            field(cert, "sig")?,
            &[
                "invite",
                sid,
                mode.label(),
                &invite.iid,
                &public(&invite.signing),
                &epoch.to_string(),
                &cert["ttl"].to_string(),
                &digest(&envelope),
            ],
        )?;
        let bundle: Bundle = serde_json::from_slice(&unseal(
            &invite.wrap,
            &format!("invite/{sid}/{}", invite.iid),
            &envelope,
        )?)?;
        ensure!(bundle.keys.contains_key(&epoch), "invalid_proof");
        let joined = self.save(&Record {
            root_id: None,
            info: Space {
                sid: sid.into(),
                name: bundle.name.clone(),
                mode,
                path: None,
                manager: false,
            },
            owner: owner.into(),
            admin: None,
            device,
            bundle,
            notes: BTreeMap::new(),
        })?;
        self.forget(&k)?;
        Ok(joined)
    }
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or_else(|| anyhow!("invalid_proof"))
}
