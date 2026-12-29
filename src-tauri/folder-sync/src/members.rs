use super::*;
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256 as KemX, Deserializable, Kem,
    OpModeR, OpModeS, Serializable,
};

#[derive(Serialize, Deserialize, Debug)]
pub struct Member {
    pub device: String,
    #[serde(rename = "box", skip_serializing)]
    pub(super) address: String,
    pub manager: bool,
    #[serde(skip_serializing)]
    pub(super) cert: Value,
    #[serde(default)]
    pub note: String,
    pub seen: i64,
}

impl FolderSync {
    pub fn status(&self, sid: &str) -> Result<Status> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        self.status_locked(sid)
    }
    pub(super) fn status_locked(&self, sid: &str) -> Result<Status> {
        let status = self.current_status(sid)?;
        if status.pending && status.manager {
            self.rotate(sid, &status)?;
            return self.current_status(sid);
        }
        Ok(status)
    }

    pub fn revoke(&self, sid: &str, device: &str) -> Result<Status> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let status = self.status_locked(sid)?;
        let record = self.read(sid)?;
        let secret = record.admin.ok_or_else(|| anyhow!("owner_required"))?;
        ensure!(
            status
                .devices
                .iter()
                .any(|m| m.device == device && !m.manager),
            "access_required"
        );
        self.relay.call(
            sid,
            &record.device,
            Some(&secret),
            Endpoint::Manage(status.acl),
            &id()?,
            json!({"op":"revoke","device":device}),
        )?;
        self.status_locked(sid)
    }

    pub(super) fn accept_members(&self, r: &mut Record, status: &mut Status) -> Result<()> {
        let sid = &r.info.sid;
        for invite in &mut status.invites {
            invite.note = r.notes.get(&invite.iid).cloned().unwrap_or_default();
        }
        for member in &mut status.devices {
            ensure!(
                r.verify_member(&member.device, &member.address, &member.cert)? == member.manager,
                "invalid_proof"
            );
            if !member.manager {
                member.note = r
                    .notes
                    .get(field(&member.cert, "iid")?)
                    .cloned()
                    .unwrap_or_default()
            }
        }
        let seen = r
            .bundle
            .keys
            .keys()
            .next_back()
            .copied()
            .ok_or_else(|| anyhow!("invalid_proof"))?;
        ensure!(seen <= status.epoch, "key_rollback");
        if seen == status.epoch {
            return Ok(());
        }
        let package = status
            .package
            .as_ref()
            .ok_or_else(|| anyhow!("key_changed"))?;
        let device = public(&r.device.seed);
        let address = r.device.address();
        let data = dec(field(package, "wrap")?)?;
        ensure!(
            data.len() > 32 && field(package, "device")? == device,
            "invalid_proof"
        );
        verify(
            &r.owner,
            field(package, "sig")?,
            &[
                "rotate",
                sid,
                status.mode.label(),
                &device,
                &address,
                &status.epoch.to_string(),
                &digest(&data),
            ],
        )?;
        let info = format!("SAG-FOLDER/1/rotate/{sid}/{device}/{}", status.epoch);
        let private = <KemX as Kem>::PrivateKey::from_bytes(&r.device.receiver)?;
        let encapped = <KemX as Kem>::EncappedKey::from_bytes(&data[..32])?;
        let bytes = hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, KemX>(
            &OpModeR::Base,
            &private,
            &encapped,
            info.as_bytes(),
            &data[32..],
            address.as_bytes(),
        )?;
        let bundle: Bundle = serde_json::from_slice(&bytes)?;
        ensure!(
            bundle.keys.contains_key(&status.epoch) && bundle.name == r.bundle.name,
            "invalid_proof"
        );
        r.bundle = bundle;
        self.save(r)?;
        if r.info.manager {
            self.change_plan(&r.info.sid, |p| p.recovery_due = true)?;
        }
        Ok(())
    }

    fn rotate(&self, sid: &str, status: &Status) -> Result<()> {
        let record = self.read(sid)?;
        let epoch = status.epoch + 1;
        let packages = Self::packages(&record, &status.devices, epoch)?;
        self.relay.call(
            sid,
            &record.device,
            record.admin.as_ref(),
            Endpoint::Manage(status.acl),
            &id()?,
            json!({"op":"rotate","epoch":epoch,"packages":packages}),
        )?;
        Ok(())
    }
    pub(super) fn packages(record: &Record, devices: &[Member], epoch: i64) -> Result<Vec<Value>> {
        let sid = &record.info.sid;
        let mut next = record.bundle.clone();
        next.keys.insert(epoch, enc(random::<32>()?));
        let admin = record.admin.ok_or_else(|| anyhow!("owner_required"))?;
        let data = serde_json::to_vec(&next)?;
        let mut packages = Vec::new();
        for member in devices {
            let dev = &member.device;
            let address = &member.address;
            let public_key = <KemX as Kem>::PublicKey::from_bytes(&key(address)?)?;
            let info = format!("SAG-FOLDER/1/rotate/{sid}/{dev}/{epoch}");
            let (head, wire) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, KemX, _>(
                &OpModeS::Base,
                &public_key,
                info.as_bytes(),
                &data,
                address.as_bytes(),
                &mut rand::rng(),
            )?;
            let mut wrapped = head.to_bytes().to_vec();
            wrapped.extend(wire);
            let sig = signature(
                &admin,
                &[
                    "rotate",
                    sid,
                    record.info.mode.label(),
                    dev,
                    address,
                    &epoch.to_string(),
                    &digest(&wrapped),
                ],
            );
            packages.push(json!({"device":dev,"wrap":enc(wrapped),"sig":sig}));
        }
        Ok(packages)
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct PendingInvite {
    pub iid: String,
    pub expires: i64,
    #[serde(default)]
    pub note: String,
}

impl FolderSync {
    pub fn update_note(&self, sid: &str, device: &str, note: &str) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let status = self.status_locked(sid)?;
        let mut r = self.read(sid)?;
        let member = status
            .devices
            .iter()
            .find(|m| m.device == device && !m.manager)
            .ok_or_else(|| anyhow!("access_required"))?;
        ensure!(note.chars().count() <= 120, "invalid_note");
        r.notes
            .insert(field(&member.cert, "iid")?.into(), note.trim().into());
        self.save(&r)?;
        Ok(())
    }
    pub fn cancel_invite(&self, sid: &str, iid: &str) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let status = self.status_locked(sid)?;
        let mut r = self.read(sid)?;
        let admin = r.admin.as_ref().ok_or_else(|| anyhow!("owner_required"))?;
        self.relay.call(
            sid,
            &r.device,
            Some(admin),
            Endpoint::Manage(status.acl),
            &id()?,
            json!({"op":"cancel_invite","iid":iid}),
        )?;
        r.notes.remove(iid);
        self.save(&r)?;
        Ok(())
    }
    pub fn leave(&self, sid: &str) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let r = self.read(sid)?;
        ensure!(!r.info.manager, "manager_cannot_leave");
        self.relay
            .call(sid, &r.device, None, Endpoint::Leave, &id()?, json!({}))?;
        self.detach(&r.info)
    }
    pub fn close(&self, sid: &str) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        let status = self.status_locked(sid)?;
        let r = self.read(sid)?;
        let admin = r.admin.as_ref().ok_or_else(|| anyhow!("owner_required"))?;
        self.relay.call(
            sid,
            &r.device,
            Some(admin),
            Endpoint::Close(status.acl),
            &id()?,
            json!({}),
        )?;
        self.detach(&r.info)
    }
    pub fn forget_revoked(&self, sid: &str) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        match self.status_locked(sid) {
            Err(e) if e.to_string() == "access_required" => self.detach(&self.read(sid)?.info),
            Err(e) => Err(e),
            Ok(_) => bail!("still_authorized"),
        }
    }
    fn detach(&self, space: &Space) -> Result<()> {
        let sid = &space.sid;
        let data = seal(
            &self.local,
            &format!("archive/{sid}"),
            &serde_json::to_vec(space)?,
        )?;
        let mut db = self.conn()?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO archives VALUES (?,?)",
            params![sid, data],
        )?;
        tx.execute("DELETE FROM copies WHERE sid=? AND kind='base'", [sid])?;
        for table in ["spaces", "plans", "manifests", "chunks", "tracked"] {
            tx.execute(&format!("DELETE FROM {table} WHERE sid=?"), [sid])?;
        }
        tx.execute("DELETE FROM intents WHERE k GLOB ?", [format!("*/{sid}/*")])?;
        tx.commit()?;
        Ok(())
    }
    pub fn archives(&self) -> Result<Vec<Space>> {
        let db = self.conn()?;
        let mut q=db.prepare("SELECT sid,data FROM archives WHERE sid NOT IN (SELECT sid FROM spaces) AND sid IN (SELECT sid FROM copies) ORDER BY rowid DESC")?;
        let mut rows = q.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let sid: String = row.get(0)?;
            let data: Vec<u8> = row.get(1)?;
            out.push(serde_json::from_slice(&unseal(
                &self.local,
                &format!("archive/{sid}"),
                &data,
            )?)?);
        }
        Ok(out)
    }
}
