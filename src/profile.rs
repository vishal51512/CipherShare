use anyhow::{Context, Result, bail, ensure};
use keyring_core as keyring;
use rcgen::{CertificateParams, KeyPair, PKCS_ED25519};
use ring::digest::{SHA256, digest};
use rusqlite::{Connection, params};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use std::{fs, io::Write, path::PathBuf};
use zeroize::Zeroizing;

pub type Cert = CertificateDer<'static>;
pub fn fingerprint(bytes: &[u8]) -> String {
    hex::encode(digest(&SHA256, bytes))
}

pub struct Profile {
    pub db: Connection,
    pub cert: Cert,
    pub key: PrivatePkcs8KeyDer<'static>,
}

fn generate() -> Result<Zeroizing<Vec<u8>>> {
    Ok(Zeroizing::new(
        KeyPair::generate_for(&PKCS_ED25519)?.serialize_der(),
    ))
}

impl Profile {
    /// An explicit portable directory opts into unencrypted file-based keys.
    pub fn open(portable: Option<PathBuf>) -> Result<Self> {
        let dir = match &portable {
            Some(p) => p.clone(),
            #[cfg(target_os = "android")]
            None => crate::android::HOME
                .get()
                .context("Android key storage unavailable")?
                .clone(),
            #[cfg(not(target_os = "android"))]
            None => directories::ProjectDirs::from("org", "CipherShare", "CipherShare")
                .context("missing home directory")?
                .data_local_dir()
                .to_owned(),
        };
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir)?;
        let db = Connection::open(dir.join("devices.sqlite"))?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS trust(id TEXT PRIMARY KEY,cert BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS history(time TEXT DEFAULT CURRENT_TIMESTAMP,peer TEXT,direction TEXT,bytes INTEGER);
BEGIN IMMEDIATE;")?;
        let mut raw = if portable.is_some() {
            let file = dir.join("device.pk8");
            match fs::read(&file) {
                Ok(b) => Zeroizing::new(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let b = generate()?;
                    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
                    temp.write_all(&b)?;
                    temp.persist_noclobber(file)?;
                    b
                }
                Err(e) => return Err(e.into()),
            }
        } else {
            let entry = identity_entry()?;
            match entry.get_secret() {
                Ok(b) => Zeroizing::new(b),
                Err(keyring::Error::NoEntry) => {
                    let b = generate()?;
                    entry.set_secret(&b)?;
                    b
                }
                Err(e) => bail!("unlock system key storage: {e}"),
            }
        };
        let key = PrivatePkcs8KeyDer::from(std::mem::take(&mut *raw));
        let pair = KeyPair::from_pkcs8_der_and_sign_algo(&key, &PKCS_ED25519)?;
        let mut params = CertificateParams::new(vec!["ciphershare.local".into()])?;
        params.serial_number = Some(1u64.into());
        let cert = params.self_signed(&pair)?.der().clone();
        db.execute_batch("COMMIT")?;
        Ok(Self { db, key, cert })
    }

    pub fn pair(&self, code: &str, id: &str) -> Result<()> {
        ensure!(code.len() <= 4096, "invalid pairing code");
        let der = hex::decode(code)?;
        ensure!(fingerprint(&der) == id, "fingerprint mismatch");
        ensure!(id != fingerprint(&self.cert), "cannot pair with self");
        rustls::RootCertStore::empty().add(Cert::from(der.clone()))?;
        self.db
            .execute("INSERT OR IGNORE INTO trust VALUES(?,?)", params![id, der])?;
        Ok(())
    }

    pub fn peer(&self, id: &str) -> Result<Cert> {
        let bytes: Vec<u8> = self
            .db
            .query_row("SELECT cert FROM trust WHERE id=?", [id], |row| row.get(0))
            .context("unknown peer, pair first")?;
        ensure!(fingerprint(&bytes) == id, "invalid trust record");
        Ok(bytes.into())
    }
}

fn identity_entry() -> Result<keyring::Entry> {
    #[cfg(target_os = "linux")]
    let store = dbus_secret_service_keyring_store::Store::new()?;
    #[cfg(target_os = "windows")]
    let store = windows_native_keyring_store::Store::new()?;
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new()?;
    #[cfg(target_os = "android")]
    let store = keyring::get_default_store().context("Android credential store unavailable")?;
    #[cfg(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "android"
    ))]
    {
        let provider: std::sync::Arc<keyring::CredentialStore> = store;
        Ok(keyring::Entry::new_in_store(
            &provider,
            "org.ciphershare",
            "ed25519-v1",
        )?)
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "android"
    )))]
    bail!("system key storage unavailable")
}
