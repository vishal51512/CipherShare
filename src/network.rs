//! One mutually authenticated session per invocation.
use crate::profile::{Cert, Profile, fingerprint};
use anyhow::{Context, Result, ensure};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use quinn::{
    Connection, Endpoint,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
};
use rustls::{RootCertStore, crypto::ring, server::WebPkiClientVerifier};
use std::{net::SocketAddr, sync::Arc, time::Duration};

const SERVICE: &str = "_ciphershare._udp.local.";
const ALPN: &[u8] = b"ciphershare/1";

pub async fn discover() -> Result<Vec<String>> {
    let daemon = ServiceDaemon::new()?;
    let events = daemon.browse(SERVICE)?;
    let mut found = std::collections::BTreeSet::new();
    let _ = tokio::time::timeout(Duration::from_secs(4), async {
        while let Ok(event) = events.recv_async().await {
            if let ServiceEvent::ServiceResolved(info) = event {
                for ip in info.get_addresses_v4() {
                    found.insert(format!("{}:{}", ip, info.get_port()));
                }
            }
        }
    })
    .await;
    daemon.shutdown()?;
    Ok(found.into_iter().collect())
}

fn advertise(port: u16) -> Result<ServiceDaemon> {
    let daemon = ServiceDaemon::new()?;
    let name = format!("share-{port}");
    daemon.register(
        ServiceInfo::new(SERVICE, &name, &format!("{name}.local."), "", port, None)?
            .enable_addr_auto(),
    )?;
    Ok(daemon)
}

#[allow(deprecated)] // The requested X25519-only profile deliberately excludes hybrid groups.
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    let mut p = ring::default_provider();
    p.kx_groups = vec![ring::kx_group::X25519];
    p.cipher_suites = vec![
        ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ring::cipher_suite::TLS13_AES_128_GCM_SHA256,
    ];
    Arc::new(p)
}

fn check(connection: &Connection, id: &str) -> Result<()> {
    let chain = connection
        .peer_identity()
        .and_then(|x| x.downcast::<Vec<Cert>>().ok())
        .context("missing peer certificate")?;
    ensure!(
        chain.len() == 1 && fingerprint(&chain[0]) == id,
        "unexpected identity"
    );
    Ok(())
}

pub async fn session(
    profile: &Profile,
    id: &str,
    addr: SocketAddr,
    listen: bool,
    visible: bool,
    route: Option<(SocketAddr, bool)>,
) -> Result<(Endpoint, Connection)> {
    let initial = ring::cipher_suite::TLS13_AES_128_GCM_SHA256
        .tls13()
        .and_then(|s| s.quic_suite())
        .context("missing initial suite")?;
    let mut roots = RootCertStore::empty();
    roots.add(profile.peer(id)?)?;
    let certs = vec![profile.cert.clone()];
    let key = profile.key.clone_key().into();
    let mut transport = quinn::TransportConfig::default();
    transport.keep_alive_interval(Some(Duration::from_secs(5)));
    transport
        .max_concurrent_uni_streams(0u32.into())
        .max_concurrent_bidi_streams(1u32.into());
    let client_bind = if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    }
    .parse()?;
    let bind = if listen { addr } else { client_bind };
    let (socket, target) = match route {
        Some((relay, direct)) => crate::relay::register(bind, relay, listen, direct).await?,
        None => (std::net::UdpSocket::bind(bind)?, addr),
    };
    socket.set_nonblocking(true)?;
    let (ep, conn) = if listen {
        let verifier =
            WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider()).build()?;
        let mut tls = rustls::ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(verifier)
            .with_single_cert(certs, key)?;
        tls.alpn_protocols = vec![ALPN.to_vec()];
        tls.send_tls13_tickets = 0;
        let mut conf = quinn::ServerConfig::with_crypto(Arc::new(QuicServerConfig::with_initial(
            Arc::new(tls),
            initial,
        )?));
        conf.transport_config(Arc::new(transport));
        let ep = Endpoint::new(
            Default::default(),
            Some(conf),
            socket,
            Arc::new(quinn::TokioRuntime),
        )?;
        eprintln!("Listening on {}", ep.local_addr()?);
        let daemon = if visible && route.is_none() {
            advertise(ep.local_addr()?.port())
                .map_err(|_| eprintln!("Discovery unavailable"))
                .ok()
        } else {
            None
        };
        let conn = loop {
            let incoming = ep.accept().await.context("endpoint closed")?;
            if let Ok(Ok(c)) =
                tokio::time::timeout(Duration::from_secs(10), incoming.into_future()).await
                && check(&c, id).is_ok()
            {
                break c;
            }
        };
        if let Some(d) = daemon {
            let _ = d.shutdown();
        }
        (ep, conn)
    } else {
        let mut tls = rustls::ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_root_certificates(roots)
            .with_client_auth_cert(certs, key)?;
        tls.alpn_protocols = vec![ALPN.to_vec()];
        tls.resumption = rustls::client::Resumption::disabled();
        let mut cfg = quinn::ClientConfig::new(Arc::new(QuicClientConfig::with_initial(
            Arc::new(tls),
            initial,
        )?));
        cfg.transport_config(Arc::new(transport));
        let ep = Endpoint::new(
            Default::default(),
            None,
            socket,
            Arc::new(quinn::TokioRuntime),
        )?;
        // Keep the registered UDP socket and NAT mapping. Only retry before
        // an authenticated session exists, never replay application bytes.
        let connect = |remote| ep.connect_with(cfg.clone(), remote, "ciphershare.local");
        let fallback = match route {
            Some((relay, true)) if target != relay => Some(relay),
            _ => None,
        };
        let budget = if fallback.is_some() { 4 } else { 15 };
        let attempt = tokio::time::timeout(Duration::from_secs(budget), connect(target)?).await;
        let conn = match (attempt, fallback) {
            (Err(_) | Ok(Err(quinn::ConnectionError::TimedOut)), Some(relay)) => {
                eprintln!("Direct connection timed out. Retrying via relay.");
                tokio::time::timeout(Duration::from_secs(15), connect(relay)?).await??
            }
            (result, _) => result??,
        };
        check(&conn, id)?;
        (ep, conn)
    };
    Ok((ep, conn))
}
