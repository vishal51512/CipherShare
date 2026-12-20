//! Sequential framing keeps memory independent of transfer size.
use crate::{paths::*, profile::fingerprint};
use anyhow::{Context, Result, ensure};
use quinn::{Connection, RecvStream, SendStream};
use ring::digest::{Context as Hash, SHA256};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tokio::{
    fs::{self, File},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
};

const BLOCK: usize = 128 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    name: String,
    size: u64,
    hash: Option<[u8; 32]>,
}

#[derive(Default)]
pub struct Control {
    pub paused: AtomicBool,
    pub cancelled: AtomicBool,
}
impl Control {
    async fn ready(&self) -> Result<()> {
        loop {
            ensure!(!self.cancelled.load(Ordering::Relaxed), "cancelled");
            if !self.paused.load(Ordering::Relaxed) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}
pub type Report<'a> = &'a (dyn Fn(u64, u64, f64) + Sync);
struct Meter<'a> {
    start: Instant,
    last: Instant,
    base: u64,
    size: u64,
    report: Report<'a>,
}
impl<'a> Meter<'a> {
    fn new(base: u64, size: u64, report: Report<'a>) -> Self {
        report(base, size, 0.);
        Self {
            start: Instant::now(),
            last: Instant::now(),
            base,
            size,
            report,
        }
    }
    fn update(&mut self, pos: u64) {
        if self.last.elapsed().as_millis() >= 200 || pos == self.size {
            (self.report)(
                pos,
                self.size,
                (pos - self.base) as f64 / self.start.elapsed().as_secs_f64().max(0.001),
            );
            self.last = Instant::now();
        }
    }
}

async fn hash(file: &mut File, size: u64, c: &Control) -> Result<Hash> {
    file.rewind().await?;
    let mut h = Hash::new(&SHA256);
    let mut buf = vec![0; BLOCK];
    let mut left = size;
    while left > 0 {
        c.ready().await?;
        let n = left.min(BLOCK as u64) as usize;
        file.read_exact(&mut buf[..n]).await?;
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(h)
}

async fn header(tx: &mut SendStream, h: Header) -> Result<()> {
    let body = serde_json::to_vec(&h)?;
    ensure!(body.len() <= 16384, "header too large");
    tx.write_u32(body.len() as u32).await?;
    tx.write_all(&body).await?;
    Ok(())
}

pub async fn send(
    conn: &Connection,
    roots: &[PathBuf],
    c: &Control,
    report: Report<'_>,
) -> Result<u64> {
    ensure!(!roots.is_empty(), "select at least one item");
    let (mut tx, mut rx) = conn.open_bi().await?;
    let mut total = 0u64;
    for root in roots {
        ensure!(root.file_name().is_some(), "select a named file or folder");
        for entry in walkdir::WalkDir::new(root)
            .follow_root_links(false)
            .max_open(16)
        {
            c.ready().await?;
            let entry = entry.map_err(|_| anyhow::anyhow!("cannot enumerate selection"))?;
            let path = entry.path();
            let rel = path.strip_prefix(root.parent().unwrap_or(Path::new("")))?;
            let name = rel
                .to_str()
                .context("non-UTF8 path")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            validate(&name)?;
            if entry.file_type().is_dir() {
                header(
                    &mut tx,
                    Header {
                        name,
                        size: 0,
                        hash: None,
                    },
                )
                .await?;
                continue;
            }
            ensure!(
                entry.file_type().is_file(),
                "links and special files are unsupported"
            );
            let mut f = File::open(path).await?;
            let size = f.metadata().await?.len();
            let digest = hash(&mut f, size, c).await?.finish();
            header(
                &mut tx,
                Header {
                    name,
                    size,
                    hash: Some(digest.as_ref().try_into()?),
                },
            )
            .await?;
            let offset = rx.read_u64().await?;
            ensure!(offset <= size, "invalid resume offset");
            let mut proof = [0; 32];
            rx.read_exact(&mut proof).await?;
            ensure!(
                hash(&mut f, offset, c).await?.finish().as_ref() == proof,
                "invalid partial data, clear receiver staging"
            );
            let mut meter = Meter::new(offset, size, report);
            let mut buf = vec![0; BLOCK];
            let mut pos = offset;
            while pos < size {
                c.ready().await?;
                let n = (size - pos).min(BLOCK as u64) as usize;
                f.read_exact(&mut buf[..n]).await?;
                tx.write_all(&buf[..n]).await?;
                pos += n as u64;
                meter.update(pos);
            }
            ensure!(rx.read_u8().await? == 1, "file rejected");
            total = total.checked_add(size).context("transfer too large")?;
        }
    }
    tx.write_u32(0).await?;
    tx.finish()?;
    ensure!(
        rx.read_to_end(1).await? == [2],
        "missing completion receipt"
    );
    Ok(total)
}

async fn accept_file(
    rx: &mut RecvStream,
    tx: &mut SendStream,
    path: &Path,
    stage: &Path,
    h: &Header,
    c: &Control,
    report: Report<'_>,
) -> Result<()> {
    let expected = h.hash.context("missing hash")?;
    let done = regular(path)?;
    let partial = stage.join(fingerprint(&serde_json::to_vec(h)?));
    let mut f = if done {
        File::open(path).await?
    } else if regular(&partial)? {
        File::options()
            .read(true)
            .append(true)
            .open(&partial)
            .await?
    } else {
        let mut options = File::options();
        #[cfg(unix)]
        options.mode(0o600);
        options
            .read(true)
            .write(true)
            .create_new(true)
            .open(&partial)
            .await?
    };
    let offset = f.metadata().await?.len();
    ensure!(
        offset <= h.size && (!done || offset == h.size),
        "destination conflict"
    );
    let prefix = hash(&mut f, offset, c).await?.finish();
    if done {
        ensure!(
            prefix.as_ref() == expected,
            "refusing to overwrite existing file"
        );
    }
    tx.write_u64(offset).await?;
    tx.write_all(prefix.as_ref()).await?;
    let mut meter = Meter::new(offset, h.size, report);
    if !done {
        let mut buf = vec![0; BLOCK];
        let mut pos = offset;
        while pos < h.size {
            c.ready().await?;
            let n = (h.size - pos).min(BLOCK as u64) as usize;
            rx.read_exact(&mut buf[..n]).await?;
            f.write_all(&buf[..n]).await?;
            pos += n as u64;
            meter.update(pos);
        }
        f.flush().await?;
        f.sync_all().await?;
        let actual = hash(&mut f, h.size, c).await?.finish();
        drop(f);
        if actual.as_ref() != expected {
            fs::remove_file(&partial).await?;
            anyhow::bail!("integrity check failed");
        }
        fs::hard_link(&partial, path)
            .await
            .context("no-clobber publication failed, check hard link support")?;
        fs::remove_file(partial).await?;
    }
    tx.write_u8(1).await?;
    Ok(())
}

pub async fn receive(
    conn: &Connection,
    root: &Path,
    peer: &str,
    c: &Control,
    report: Report<'_>,
) -> Result<u64> {
    let (mut tx, mut rx) = conn.accept_bi().await?;
    fs::create_dir_all(root).await?;
    directory(root)?;
    let stage = root.join(STAGE);
    directory(&stage)?;
    let stage = stage.join(fingerprint(peer.as_bytes()));
    directory(&stage)?;
    // Even a pre-existing staging lock must never cause truncation or link traversal.
    let lock_path = stage.join("lock");
    let lock = if regular(&lock_path)? {
        std::fs::File::options()
            .read(true)
            .write(true)
            .open(lock_path)?
    } else {
        std::fs::File::create_new(lock_path)?
    };
    lock.try_lock()
        .context("another receive session is active")?;
    let mut total = 0u64;
    loop {
        c.ready().await?;
        let len = rx.read_u32().await?;
        if len == 0 {
            break;
        }
        ensure!(len <= 16384, "oversized header");
        let mut bytes = vec![0; len as usize];
        rx.read_exact(&mut bytes).await?;
        let h: Header = serde_json::from_slice(&bytes)?;
        let path = destination(root, &h.name, h.hash.is_none())?;
        if h.hash.is_some() {
            total = total.checked_add(h.size).context("transfer too large")?;
            accept_file(&mut rx, &mut tx, &path, &stage, &h, c, report).await?;
        } else {
            ensure!(h.size == 0, "invalid folder");
        }
    }
    rx.read_to_end(0).await?;
    tx.write_u8(2).await?;
    tx.finish()?;
    let _ = tokio::time::timeout(Duration::from_secs(5), tx.stopped()).await;
    Ok(total)
}
