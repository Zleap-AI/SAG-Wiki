use super::*;
use files::{component, Local};

pub(super) const CHUNK: usize = 4_000_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Meta {
    pub parent: String,
    pub name: String,
    pub hash: String,
    pub modified: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Entry {
    pub eid: String,
    pub version: i64,
    pub kind: String,
    pub epoch: i64,
    pub object_epoch: i64,
    pub oid: String,
    pub meta: String,
    pub hashes: Vec<String>,
    pub sig: String,
    pub author: String,
    #[serde(rename = "box")]
    pub box_key: String,
    pub proof: Value,
    pub size: u64,
    pub seq: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Tracked {
    pub identity: String,
    pub entry: Entry,
    pub meta: Meta,
    pub path: String,
}
impl Record {
    pub(super) fn secret(&self, epoch: i64, usage: &str) -> Result<[u8; 32]> {
        let secret = self
            .bundle
            .keys
            .get(&epoch)
            .ok_or_else(|| anyhow!("key_changed"))?;
        Ok(derive(&key(secret)?, &self.info.sid, usage))
    }
    pub(super) fn is_writer(&self) -> bool {
        self.info.manager || self.info.mode == Mode::Two
    }
    pub(super) fn verify_member(&self, dev: &str, address: &str, cert: &Value) -> Result<bool> {
        let epoch = cert["epoch"]
            .as_i64()
            .ok_or_else(|| anyhow!("invalid_proof"))?
            .to_string();
        let sid = &self.info.sid;
        let mode = self.info.mode.label();
        let sig = field(cert, "sig")?;
        if let Some(iid) = cert["iid"].as_str() {
            let ticket = field(cert, "ticket")?;
            verify(
                &self.owner,
                sig,
                &[
                    "invite",
                    sid,
                    mode,
                    iid,
                    ticket,
                    &epoch,
                    &cert["ttl"].to_string(),
                    field(cert, "digest")?,
                ],
            )?;
            verify(
                ticket,
                field(cert, "bind")?,
                &["join", sid, iid, dev, address, field(cert, "claim")?],
            )?;
            Ok(false)
        } else {
            verify(
                &self.owner,
                sig,
                &["owner", sid, mode, dev, address, &epoch],
            )?;
            Ok(true)
        }
    }
}
impl Entry {
    fn fields(&self, sid: &str) -> Result<Vec<String>> {
        Ok(vec![
            "entry".into(),
            sid.into(),
            self.eid.clone(),
            (self.version - 1).to_string(),
            self.kind.clone(),
            self.epoch.to_string(),
            self.object_epoch.to_string(),
            self.author.clone(),
            self.oid.clone(),
            digest(dec(&self.meta)?),
            self.hashes.join(","),
        ])
    }
    fn scope(&self, sid: &str) -> String {
        format!(
            "meta/{sid}/{}/{}/{}/{}/{}/{}",
            self.eid, self.version, self.kind, self.epoch, self.object_epoch, self.oid
        )
    }
    fn chunk_scope(&self, sid: &str, part: usize, total: usize) -> String {
        format!(
            "file/{sid}/{}/{}/{}/{part}/{total}",
            self.eid, self.oid, self.object_epoch
        )
    }
    pub(super) fn check(&self, record: &Record) -> Result<Option<Meta>> {
        ensure!(
            self.version >= 1
                && self.eid.len() == 32
                && self.eid.bytes().all(|v| v.is_ascii_hexdigit())
                && self.epoch >= 1,
            "invalid_proof"
        );
        ensure!(
            record.verify_member(&self.author, &self.box_key, &self.proof)?
                || record.info.mode == Mode::Two,
            "invalid_proof"
        );
        let sid = &record.info.sid;
        let fields = self.fields(sid)?;
        verify(
            &self.author,
            &self.sig,
            &fields.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
        if self.kind == "deleted" {
            return Ok(None);
        }
        ensure!(
            self.kind == "dir"
                || self.kind == "file" && self.hashes.len() <= 5 && !self.hashes.is_empty(),
            "invalid_proof"
        );
        let secret = record.secret(self.epoch, "metadata")?;
        let meta: Meta =
            serde_json::from_slice(&unseal(&secret, &self.scope(sid), &dec(&self.meta)?)?)?;
        component(&meta.name)?;
        Ok(Some(meta))
    }
}

impl FolderSync {
    pub(super) fn data_call(&self, r: &Record, op: &str, body: Value) -> Result<Value> {
        self.relay
            .call(&r.info.sid, &r.device, None, Endpoint::Sync, op, body)
    }
    pub(super) fn commit(
        &self,
        r: &Record,
        op: &str,
        head: &mut i64,
        body: Value,
    ) -> Result<Value> {
        let res = self.relay.call(
            &r.info.sid,
            &r.device,
            None,
            Endpoint::Commit(*head),
            op,
            body,
        )?;
        ensure!(res["head"] == *head + 1, "relay_response");
        *head += 1;
        Ok(res)
    }
    pub(super) fn snapshot(&self, r: &Record) -> Result<(i64, BTreeMap<String, Entry>)> {
        let sid = &r.info.sid;
        let scope = format!("manifest/{sid}");
        let saved: Option<Vec<u8>> = self
            .conn()?
            .query_row("SELECT data FROM manifests WHERE sid=?", [sid], |row| {
                row.get(0)
            })
            .optional()?;
        let mut incremental = saved.is_some();
        let (cursor, mut entries): (i64, BTreeMap<String, Entry>) = match saved {
            Some(raw) => serde_json::from_slice(&unseal(&self.local, &scope, &raw)?)?,
            None => (0, BTreeMap::new()),
        };
        let mut after = cursor;
        let mut head = None;
        loop {
            let op = if incremental { "pull" } else { "snapshot" };
            let response =
                match self.data_call(r, &id()?, json!({"op":op,"after":after,"head":head})) {
                    Err(e) if incremental && e.to_string() == "snapshot_required" => {
                        incremental = false;
                        entries.clear();
                        after = 0;
                        head = None;
                        continue;
                    }
                    other => other?,
                };
            let current = response["head"]
                .as_i64()
                .ok_or_else(|| anyhow!("relay_response"))?;
            ensure!(
                current >= cursor && head.is_none_or(|h| h == current),
                "snapshot_changed"
            );
            head = Some(current);
            let list: Vec<Entry> = serde_json::from_value(response["entries"].clone())?;
            for entry in list {
                ensure!(
                    entry.seq > after && entry.seq <= current && entries.len() < 100000,
                    "invalid_proof"
                );
                entry.check(r)?;
                after = entry.seq;
                entries.insert(entry.eid.clone(), entry);
            }
            if response["more"] == false {
                if !incremental || current != cursor {
                    let data = seal(
                        &self.local,
                        &scope,
                        &serde_json::to_vec(&(current, &entries))?,
                    )?;
                    self.conn()?.execute(
                        "INSERT OR REPLACE INTO manifests VALUES (?,?)",
                        params![sid, data],
                    )?;
                }
                break;
            }
            ensure!(
                response["next"] == after && after < current,
                "relay_response"
            );
        }
        Ok((head.unwrap(), entries))
    }
    pub(super) fn download(&self, r: &Record, item: &Tracked) -> Result<Vec<u8>> {
        let e = &item.entry;
        let sid = &r.info.sid;
        let key = r.secret(e.object_epoch, "body")?;
        let mut bytes = Vec::new();
        for (i, want) in e.hashes.iter().enumerate() {
            self.step(sid, "download", &item.path, i, e.hashes.len())?;
            let cached = self.chunk(sid, &e.oid, i)?;
            let chunk = if let Some((data, _)) = cached {
                data
            } else {
                let out = match self.data_call(
                    r,
                    &id()?,
                    json!({"op":"get_chunk","eid":e.eid,"oid":e.oid,"version":e.version,"part":i}),
                ) {
                    Err(err) if err.to_string() == "object_changed" => {
                        self.clear_chunks(sid, &e.oid)?;
                        anyhow::bail!("snapshot_changed")
                    }
                    result => result?,
                };
                let data = dec(field(&out, "data")?)?;
                ensure!(
                    digest(&data) == *want && data.len() <= CHUNK + 40,
                    "invalid_proof"
                );
                self.save_chunk(sid, &e.oid, i, &data, true)?;
                data
            };
            ensure!(
                digest(&chunk) == *want && chunk.len() <= CHUNK + 40,
                "invalid_proof"
            );
            bytes.extend(unseal(
                &key,
                &e.chunk_scope(sid, i, e.hashes.len()),
                &chunk,
            )?);
        }
        ensure!(
            digest(&bytes) == item.meta.hash && bytes.len() as u64 == e.size,
            "invalid_proof"
        );
        files::validate(&item.path, &bytes)?;
        self.clear_chunks(sid, &e.oid)?;
        Ok(bytes)
    }
    fn chunk(&self, sid: &str, oid: &str, part: usize) -> Result<Option<(Vec<u8>, bool)>> {
        Ok(self
            .conn()?
            .query_row(
                "SELECT data,done FROM chunks WHERE sid=? AND oid=? AND part=?",
                params![sid, oid, part],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }
    fn save_chunk(
        &self,
        sid: &str,
        oid: &str,
        part: usize,
        cipher: &[u8],
        done: bool,
    ) -> Result<()> {
        self.conn()?.execute(
            "INSERT OR REPLACE INTO chunks(sid,oid,part,stamp,data,done) VALUES (?,?,?,?,?,?)",
            params![sid, oid, part, (self.clock)(), cipher, done],
        )?;
        Ok(())
    }
    fn clear_chunks(&self, sid: &str, oid: &str) -> Result<()> {
        self.conn()?
            .execute("DELETE FROM chunks WHERE sid=? AND oid=?", [sid, oid])?;
        Ok(())
    }
    pub(super) fn upload(
        &self,
        r: &Record,
        parent: String,
        file: &Local,
        epoch: i64,
        previous: Option<&Tracked>,
        head: &mut i64,
    ) -> Result<(Tracked, Option<Vec<u8>>)> {
        let sid = &r.info.sid;
        let dev = public(&r.device.seed);
        let mut e = Entry {
            eid: if let Some(old) = previous {
                old.entry.eid.clone()
            } else {
                id()?
            },
            version: previous.map_or(1, |old| old.entry.version + 1),
            kind: if file.dir { "dir" } else { "file" }.into(),
            epoch,
            object_epoch: if file.dir { 0 } else { epoch },
            oid: if file.dir { String::new() } else { id()? },
            meta: String::new(),
            hashes: Vec::new(),
            sig: String::new(),
            author: dev,
            box_key: r.device.address(),
            proof: Value::Null,
            size: file.size,
            seq: 0,
        };
        let reuse = previous.filter(|old| !file.dir && file.hash == old.meta.hash);
        if let Some(old) = reuse {
            e.oid = old.entry.oid.clone();
            e.object_epoch = old.entry.object_epoch;
            e.hashes.clone_from(&old.entry.hashes);
        }
        let meta = Meta {
            parent,
            name: file.path.rsplit('/').next().unwrap().into(),
            hash: file.hash.clone(),
            modified: file.modified,
        };
        e.meta = enc(seal(
            &r.secret(epoch, "metadata")?,
            &e.scope(sid),
            &serde_json::to_vec(&meta)?,
        )?);
        let plan = serde_json::to_vec(&(
            &file.path,
            &file.hash,
            &meta.parent,
            epoch,
            previous.map(|t| (&t.entry.eid, t.entry.version)),
        ))?;
        let k = format!(
            "put/{sid}/{}",
            enc(derive(&self.local, sid, &format!("plan/{}", digest(plan))))
        );
        let (mut e, operation) = self.intent(&k, || Ok((e, id()?)))?;
        let mut source = None;
        if !file.dir && reuse.is_none() {
            let bytes = files::read(r.info.path.as_ref().unwrap(), &file.path)?;
            ensure!(digest(&bytes) == file.hash, "local_changed");
            let n = bytes.len().div_ceil(CHUNK).max(1);
            let secret = r.secret(epoch, "body")?;
            for part in 0..n {
                self.step(sid, "upload", &file.path, part, n)?;
                let raw = &bytes[part * CHUNK..bytes.len().min((part + 1) * CHUNK)];
                let (data, done) = match self.chunk(sid, &e.oid, part)? {
                    Some(stored) => stored,
                    None => {
                        let cipher = seal(&secret, &e.chunk_scope(sid, part, n), raw)?;
                        self.save_chunk(sid, &e.oid, part, &cipher, false)?;
                        (cipher, false)
                    }
                };
                let hash = digest(&data);
                if !done {
                    let part_op = &digest(format!("{operation}/{part}"))[..32];
                    let res=self.data_call(r,part_op,json!({"op":"put_chunk","eid":e.eid,"oid":e.oid,"epoch":epoch,"part":part,"data":enc(&data)}))?;
                    ensure!(res["digest"] == hash, "invalid_proof");
                    self.conn()?.execute(
                        "UPDATE chunks SET done=1 WHERE sid=? AND oid=? AND part=?",
                        params![sid, e.oid, part],
                    )?;
                }
                e.hashes.push(hash);
            }
            source = Some(bytes);
        }
        let fields = e.fields(sid)?;
        e.sig = signature(
            &r.device.seed,
            &fields.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        self.step(sid, "commit", &file.path, e.hashes.len(), e.hashes.len())?;
        let res = self.commit(
            r,
            &operation,
            head,
            json!({"op":"commit","eid":e.eid,"base":e.version-1,"kind":e.kind,"epoch":e.epoch,
 "object_epoch":e.object_epoch,"oid":e.oid,"meta":e.meta,"hashes":e.hashes,"sig":e.sig}),
        )?;
        ensure!(res["version"] == e.version, "relay_response");
        self.forget(&k)?;
        if source.is_some() {
            self.clear_chunks(sid, &e.oid)?;
        }
        e.seq = res["head"]
            .as_i64()
            .ok_or_else(|| anyhow!("relay_response"))?;
        Ok((
            Tracked {
                entry: e,
                meta,
                path: file.path.clone(),
                identity: file.identity.clone(),
            },
            source,
        ))
    }
}
