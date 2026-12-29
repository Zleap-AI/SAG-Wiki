use super::*;
use std::io::{Read, Write};

#[derive(Serialize, Deserialize)]
struct Recovery {
    version: u8,
    sid: String,
    admin: [u8; 32],
    mode: Mode,
    acl: i64,
    bundle: Bundle,
}

#[derive(Deserialize)]
struct Roster {
    owner: String,
    mode: Mode,
    acl: i64,
    epoch: i64,
    head: i64,
    required: Vec<i64>,
    devices: Vec<Member>,
}

impl FolderSync {
    pub fn export_recovery(&self, sid: &str, pass: &str, path: &Path) -> Result<()> {
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        ensure!(pass.trim().chars().count() >= 10, "weak_password");
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("invalid_path"))?
            .canonicalize()?;
        ensure!(
            !self
                .spaces()?
                .iter()
                .any(|s| s.path.as_ref().is_some_and(|root| parent.starts_with(root))),
            "outside_required"
        );
        let status = self.status_locked(sid)?;
        let r = self.read(sid)?;
        let data = Recovery {
            version: 1,
            sid: sid.into(),
            admin: r.admin.ok_or_else(|| anyhow!("owner_required"))?,
            mode: r.info.mode,
            acl: status.acl,
            bundle: r.bundle,
        };
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        let mut recipient = age::scrypt::Recipient::new(pass.to_owned().into());
        recipient.set_work_factor(17);
        let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as _))?;
        let mut writer = encryptor.wrap_output(&mut file)?;
        writer.write_all(&serde_json::to_vec(&data)?)?;
        writer.finish()?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)?;
        self.change_plan(sid, |p| p.recovery_due = false)?;
        Ok(())
    }

    pub fn recover(&self, path: &Path, pass: &str) -> Result<Space> {
        let meta = path.symlink_metadata()?;
        ensure!(meta.is_file() && meta.len() <= 1_000_000, "bad_recovery");
        let mut identity = age::scrypt::Identity::new(pass.to_owned().into());
        identity.set_max_work_factor(17);
        let mut raw = Vec::new();
        let dec =
            age::Decryptor::new(fs::File::open(path)?).map_err(|_| anyhow!("bad_recovery"))?;
        dec.decrypt(std::iter::once(&identity as _))
            .map_err(|_| anyhow!("bad_recovery"))?
            .take(1_000_001)
            .read_to_end(&mut raw)
            .map_err(|_| anyhow!("bad_recovery"))?;
        let saved: Recovery = serde_json::from_slice(&raw).map_err(|_| anyhow!("bad_recovery"))?;
        let owner = public(&saved.admin);
        let sid = &saved.sid;
        let mutex = self.membership(sid);
        let _member = mutex.lock().unwrap();
        ensure!(
            saved.version == 1 && space_id(&owner)? == *sid,
            "bad_recovery"
        );
        ensure!(
            !self.spaces()?.iter().any(|s| s.sid == *sid),
            "already_joined"
        );
        let k = format!("recover/{sid}/{}", digest(&raw));
        let r = Record {
            info: Space {
                sid: sid.clone(),
                name: saved.bundle.name.clone(),
                mode: saved.mode,
                path: None,
                manager: true,
            },
            root_id: None,
            admin: Some(saved.admin),
            owner,
            device: self.intent(&k, Device::new)?,
            bundle: saved.bundle,
            notes: BTreeMap::new(),
        };
        let reply = self.relay.call(
            sid,
            &r.device,
            r.admin.as_ref(),
            Endpoint::RecoverInfo,
            &id()?,
            json!({"op":"recovery_info"}),
        )?;
        let mut roster: Roster = serde_json::from_value(reply)?;
        ensure!(
            roster.owner == r.owner
                && roster.mode == saved.mode
                && roster.acl >= saved.acl
                && roster.devices.iter().filter(|d| d.manager).count() == 1,
            "invalid_proof"
        );
        for m in &roster.devices {
            ensure!(
                r.verify_member(&m.device, &m.address, &m.cert)? == m.manager,
                "invalid_proof"
            );
        }
        let device = public(&r.device.seed);
        let address = r.device.address();
        let manager = roster
            .devices
            .iter_mut()
            .find(|m| m.manager)
            .ok_or_else(|| anyhow!("invalid_proof"))?;
        // A lost response may already have registered this exact replacement.
        if manager.device != device {
            ensure!(
                roster.required.iter().all(|e| r
                    .bundle
                    .keys
                    .get(e)
                    .is_some_and(|v| key(v).is_ok()))
                    && r.bundle.keys.keys().next_back() == Some(&roster.epoch),
                "outdated_recovery"
            );
            manager.device = device.clone();
            manager.address = address.clone();
            let epoch = roster.epoch + 1;
            let cert = signature(
                &saved.admin,
                &[
                    "owner",
                    sid,
                    saved.mode.label(),
                    &device,
                    &address,
                    &epoch.to_string(),
                ],
            );
            let packages = Self::packages(&r, &roster.devices, epoch)?;
            self.relay.call(sid,&r.device,r.admin.as_ref(),Endpoint::Manage(roster.acl),&id()?,
                json!({"op":"recover","epoch":epoch,"box":address,"cert":cert,"head":roster.head,"packages":packages}))?;
        } else {
            ensure!(manager.address == address, "invalid_proof");
        }
        self.save(&r)?;
        self.forget(&k)?;
        self.status_locked(sid)?;
        Ok(r.info)
    }
}
