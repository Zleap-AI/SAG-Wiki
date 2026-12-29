use super::{digest, random, unseal};
use anyhow::{anyhow, ensure, Result};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::{fs, io::Write, path::Path};

/// Keep only the key fingerprint in the movable database. A missing key file
/// after enrollment must never cause a new key or another Keychain prompt.
pub(super) fn load(
    db: &mut Connection,
    dir: &Path,
    legacy: impl FnOnce() -> Result<[u8; 32]>,
) -> Result<[u8; 32]> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS local_key (fingerprint TEXT NOT NULL)")?;
    let stored: Option<String> = tx
        .query_row("SELECT fingerprint FROM local_key", [], |r| r.get(0))
        .optional()?;
    if let Some(id) = stored {
        ensure!(
            id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "local_key_unavailable"
        );
        return read_key(dir, &id);
    }

    // A cancelled first sync can leave an empty database. Only ask the old
    // credential store for a key if there is encrypted state to migrate.
    let sample: Option<(String, Vec<u8>)> = tx
        .query_row(
            "SELECT 'space/' || sid, record FROM spaces
         UNION ALL SELECT 'archive/' || sid, data FROM archives
         UNION ALL SELECT k, data FROM intents
         UNION ALL SELECT 'plan/' || sid, data FROM plans LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let key = if let Some((context, encrypted)) = sample {
        let key = legacy()?;
        unseal(&key, &context, &encrypted).map_err(|_| anyhow!("key_store_unavailable"))?;
        key
    } else {
        random()?
    };
    let id = digest(key);
    save_key(dir, &id, &key).map_err(|err| {
        eprintln!("folder-sync: cannot save local key: {err}");
        anyhow!("local_key_unavailable")
    })?;
    // A second library may already have imported the same legacy key.
    let verified = read_key(dir, &id)?;
    tx.execute("INSERT INTO local_key VALUES (?)", [&id])?;
    tx.commit()?;
    Ok(verified)
}

fn read_key(dir: &Path, id: &str) -> Result<[u8; 32]> {
    let path = dir.join(format!("{id}.key"));
    let meta = fs::symlink_metadata(&path).map_err(|_| anyhow!("local_key_unavailable"))?;
    ensure!(meta.is_file() && meta.len() == 32, "local_key_unavailable");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            meta.permissions().mode() & 0o077 == 0,
            "local_key_unavailable"
        );
    }
    let key = fs::read(path).map_err(|_| anyhow!("local_key_unavailable"))?;
    ensure!(digest(&key) == id, "local_key_unavailable");
    key.try_into().map_err(|_| anyhow!("local_key_unavailable"))
}

fn save_key(dir: &Path, id: &str, key: &[u8; 32]) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    ensure!(fs::symlink_metadata(dir)?.is_dir(), "local_key_unavailable");
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME")?;
        let output = sag_client::run_captured(
            std::process::Command::new("icacls").arg(file.path()).args([
                "/inheritance:r",
                "/grant:r",
                &format!("{user}:F"),
            ]),
        )?;
        ensure!(output.status.success(), "local_key_unavailable");
    }
    file.write_all(key)?;
    file.as_file().sync_all()?;
    if let Err(err) = file.persist_noclobber(dir.join(format!("{id}.key"))) {
        if err.error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(err.error.into());
        }
    }
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
