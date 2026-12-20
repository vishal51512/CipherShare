use anyhow::{Result, ensure};
use ciphershare::{
    network,
    package::package,
    profile::{Profile, fingerprint},
    transfer::Control,
};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

#[derive(Parser)]
#[command(version, about = "Share files over mutually authenticated QUIC")]
struct Cli {
    /// Opt into an unencrypted file identity in a private directory
    #[arg(long, global = true)]
    portable: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// Run a one-pair UDP rendezvous and opaque forwarding service
    Relay {
        bind: SocketAddr,
        receiver_ip: std::net::IpAddr,
        sender_ip: std::net::IpAddr,
    },
    /// Show fingerprint and public pairing code
    Identity {
        #[arg(long)]
        qr: bool,
    },
    /// Import public code after independently checking the fingerprint
    Pair {
        code: String,
        fingerprint: String,
    },
    /// Verify a pinned identity
    Verify {
        peer: String,
    },
    Trusted,
    Forget {
        peer: String,
    },
    History,
    /// Browse LAN advertisements for four seconds
    Discover,
    /// Send files and folders to a paired receiver
    Send {
        peer: String,
        address: SocketAddr,
        /// Interpret address as the rendezvous server
        #[arg(long)]
        relay: bool,
        /// Try a direct connection first and relay on timeout
        #[arg(long, requires = "relay")]
        punch: bool,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Accept one transfer from the specified trusted sender
    Receive {
        peer: String,
        output: PathBuf,
        #[arg(long, default_value = "0.0.0.0:45454")]
        bind: SocketAddr,
        #[arg(long)]
        hidden: bool,
        #[arg(long)]
        relay: Option<SocketAddr>,
        #[arg(long, requires = "relay")]
        punch: bool,
    },
    /// Encrypt a file in age v1 format
    Pack {
        source: PathBuf,
        target: PathBuf,
    },
    /// Authenticate and decrypt an age v1 package
    Unpack {
        source: PathBuf,
        target: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let decrypt = matches!(cli.cmd, Cmd::Unpack { .. });
    match cli.cmd {
        Cmd::Pack { source, target } | Cmd::Unpack { source, target } => {
            let password = rpassword::prompt_password("Passphrase: ")?;
            if !decrypt {
                ensure!(
                    password == rpassword::prompt_password("Repeat: ")?,
                    "passphrases differ"
                );
            }
            return package(&source, &target, password, decrypt);
        }
        Cmd::Relay {
            bind,
            receiver_ip,
            sender_ip,
        } => return ciphershare::relay::serve(bind, [receiver_ip, sender_ip]).await,
        Cmd::Discover => {
            for a in network::discover().await? {
                writeln!(std::io::stdout(), "{a}")?
            }
            return Ok(());
        }
        _ => (),
    }
    let p = Profile::open(cli.portable)?;
    match cli.cmd {
        Cmd::Identity { qr } => {
            let id = fingerprint(&p.cert);
            writeln!(std::io::stdout(), "{id}\n{}", hex::encode(&p.cert))?;
            if qr {
                writeln!(
                    std::io::stdout(),
                    "{}",
                    qrcode::QrCode::new(id)?
                        .render::<qrcode::render::unicode::Dense1x2>()
                        .build()
                )?;
            }
        }
        Cmd::Pair { code, fingerprint } => p.pair(&code, &fingerprint)?,
        Cmd::Forget { peer } => {
            ensure!(
                p.db.execute("DELETE FROM trust WHERE id=?", [peer])? == 1,
                "unknown device"
            );
        }
        Cmd::Verify { peer } => writeln!(std::io::stdout(), "{}", fingerprint(&p.peer(&peer)?))?,
        Cmd::History | Cmd::Trusted => {
            let sql = if matches!(cli.cmd, Cmd::History) {
                "SELECT time||' UTC '||direction||' '||peer||' '||bytes||' bytes' FROM history ORDER BY rowid DESC LIMIT 100"
            } else {
                "SELECT id FROM trust"
            };
            for r in
                p.db.prepare(sql)?
                    .query_map([], |r| r.get::<_, String>(0))?
            {
                writeln!(std::io::stdout(), "{}", r?)?
            }
        }
        Cmd::Send {
            peer,
            address,
            paths,
            relay,
            punch,
        } => {
            run(
                &p,
                &peer,
                address,
                paths,
                None,
                false,
                relay.then_some((address, punch)),
            )
            .await?
        }
        Cmd::Receive {
            peer,
            bind,
            output,
            hidden,
            relay,
            punch,
        } => {
            run(
                &p,
                &peer,
                bind,
                vec![],
                Some(output),
                !hidden,
                relay.map(|a| (a, punch)),
            )
            .await?
        }
        _ => unreachable!(),
    }
    Ok(())
}

async fn run(
    p: &Profile,
    peer: &str,
    addr: SocketAddr,
    paths: Vec<PathBuf>,
    output: Option<PathBuf>,
    visible: bool,
    route: Option<(SocketAddr, bool)>,
) -> Result<()> {
    let c = Arc::new(Control::default());
    let controls = c.clone();
    eprintln!("Enter p to pause, r to resume or c to cancel");
    std::thread::spawn(move || {
        for s in std::io::stdin().lines().map_while(Result::ok) {
            match s.trim() {
                "p" => controls.paused.store(true, Ordering::Relaxed),
                "r" => controls.paused.store(false, Ordering::Relaxed),
                "c" => controls.cancelled.store(true, Ordering::Relaxed),
                _ => (),
            }
        }
    });
    let progress = |pos, size, speed| eprintln!("{pos}/{size} bytes {speed:.0} B/s");
    let sig = c.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            sig.cancelled.store(true, Ordering::Relaxed);
        }
    });
    let bytes = ciphershare::job::Job {
        peer: peer.into(),
        address: addr,
        paths,
        output,
        visible,
        route,
    }
    .run(p, &c, &progress)
    .await?;
    writeln!(std::io::stdout(), "Complete: {bytes} bytes")?;
    Ok(())
}
