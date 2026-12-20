//! Shared lifecycle for the CLI and native bridge.
use crate::{
    network,
    profile::Profile,
    transfer::{self, Control, Report},
};
use anyhow::{Result, bail};
use std::{net::SocketAddr, path::PathBuf, sync::atomic::Ordering, time::Duration};

#[derive(serde::Deserialize)]
pub struct Job {
    pub peer: String,
    pub address: SocketAddr,
    pub paths: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub visible: bool,
    pub route: Option<(SocketAddr, bool)>,
}

async fn cancelled(c: &Control) {
    while !c.cancelled.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
impl Job {
    pub async fn run(&self, p: &Profile, c: &Control, progress: Report<'_>) -> Result<u64> {
        let peer = &self.peer;
        let (ep, conn) = tokio::select! {
        r=network::session(p,peer,self.address,self.output.is_some(),self.visible,self.route)=>r?,
        _=cancelled(c)=>bail!("cancelled"),
        };
        let operation = async {
            if let Some(dir) = &self.output {
                transfer::receive(&conn, dir, peer, c, progress).await
            } else {
                transfer::send(&conn, &self.paths, c, progress).await
            }
        };
        let result = tokio::select! {
        r=operation=>r,
        _=cancelled(c)=>Err(anyhow::anyhow!("cancelled")),
        };
        if result.is_ok() {
            conn.close(0u32.into(), b"done")
        } else {
            conn.close(1u32.into(), b"aborted")
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), ep.wait_idle()).await;
        let bytes = result?;
        let direction = if self.output.is_some() {
            "receive"
        } else {
            "send"
        };
        p.db.execute(
            "INSERT INTO history(peer,direction,bytes) VALUES(?,?,?)",
            rusqlite::params![peer, direction, i64::try_from(bytes)?],
        )?;
        Ok(bytes)
    }
}
