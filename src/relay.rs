//! Single-session UDP rendezvous and forwarding. The relay never terminates QUIC.
use anyhow::{Context, Result, ensure};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    net::{IpAddr, SocketAddr, UdpSocket as StdSocket},
    time::Duration,
};
use tokio::{
    net::UdpSocket,
    time::{sleep, timeout},
};

const HELLO: &[u8] = b"CSH1";
const PROOF: &[u8] = b"CSP1";
const READY: &[u8] = b"CSR1";

/// Require address validation and an administrator-provided IP allowlist.
pub async fn serve(bind: SocketAddr, allowed: [IpAddr; 2]) -> Result<()> {
    let sock = UdpSocket::bind(bind).await?;
    eprintln!("Relay listening on {}", sock.local_addr()?);
    let mut buf = [0; 65535];
    let mut pair = [None; 2];
    let mut challenges = [([0; 16], None); 2];
    let random = SystemRandom::new();
    loop {
        let (n, src) = timeout(Duration::from_secs(90), sock.recv_from(&mut buf)).await??;
        let msg = &buf[..n];
        if !allowed.contains(&src.ip()) {
            continue;
        }
        if n == 21 && msg[4] < 2 {
            let i = msg[4] as usize;
            if src.ip() != allowed[i] || pair[1 - i] == Some(src) {
                continue;
            }
            if msg.starts_with(HELLO) && pair[i].is_none() {
                let (nonce, address) = &mut challenges[i];
                random
                    .fill(nonce)
                    .map_err(|_| anyhow::anyhow!("random source unavailable"))?;
                *address = Some(src);
                sock.send_to(&[PROOF, &[i as u8], nonce].concat(), src)
                    .await?;
                continue;
            }
            if msg.starts_with(PROOF) && challenges[i] == (msg[5..].try_into()?, Some(src)) {
                pair[i] = Some(src);
                continue;
            }
        }
        if let [Some(a), Some(b)] = pair {
            if src != a && src != b {
                continue;
            }
            let other = if src == a { b } else { a };
            if msg.starts_with(HELLO) && n == 21 {
                sock.send_to(&[READY, other.to_string().as_bytes()].concat(), src)
                    .await?;
            } else if n > 0 {
                sock.send_to(msg, other).await?;
            }
        }
    }
}

/// Register the actual QUIC socket, keeping the outbound NAT mapping alive.
/// Direct mode requires the rendezvous operator to report endpoints honestly.
pub async fn register(
    bind: SocketAddr,
    relay: SocketAddr,
    listen: bool,
    direct: bool,
) -> Result<(StdSocket, SocketAddr)> {
    let sock = UdpSocket::bind(bind).await?;
    let mut hello = [0; 21];
    hello[..4].copy_from_slice(HELLO);
    hello[4] = u8::from(!listen);
    let mut buf = [0; 128];
    let peer: SocketAddr = timeout(Duration::from_secs(60), async {
        loop {
            sock.send_to(&hello, relay).await?;
            if let Ok(Ok((n, src))) =
                timeout(Duration::from_millis(350), sock.recv_from(&mut buf)).await
            {
                if src != relay {
                    continue;
                }
                if n == 21 && buf.starts_with(PROOF) {
                    sock.send_to(&buf[..n], relay).await?;
                } else if buf[..n].starts_with(READY) {
                    break Ok::<SocketAddr, anyhow::Error>(
                        std::str::from_utf8(&buf[4..n])?.parse()?,
                    );
                }
            }
        }
    })
    .await
    .context("rendezvous timed out")?
    .context("invalid rendezvous response")?;
    if direct {
        ensure!(
            !peer.ip().is_multicast() && !peer.ip().is_unspecified() && peer.port() != 0,
            "invalid peer"
        );
        for _ in 0..4 {
            sock.send_to(b"\0", peer).await?;
            sleep(Duration::from_millis(75)).await;
        }
    }
    Ok((sock.into_std()?, if direct { peer } else { relay }))
}
