"""Optional one-transfer WebRTC adapter. Rust owns the QUIC session and files."""
import argparse
import asyncio
import json
import os
from pathlib import Path
import sys
import tempfile

from aiortc import RTCConfiguration, RTCIceServer, RTCPeerConnection, RTCSessionDescription

HOST = "127.0.0.1"
LABEL = "ciphershare-quic-v1"


def publish(path, description):
    # Publish only a complete offer/answer. Never overwrite a previous session.
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        staged = Path(tmp, "signal")
        with open(os.open(staged, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as fp:
            json.dump({"sdp": description.sdp, "type": description.type}, fp)
        os.link(staged, path)
    print(f"Published {description.type}. Exchange it over an authenticated channel.", flush=True)


async def read_signal(path, kind):
    while not path.exists():
        await asyncio.sleep(.2)
    with path.open("rb") as fp:
        raw = fp.read(65537)
    if len(raw) > 65536:
        raise ValueError("signal too large")
    data = json.loads(raw)
    sdp = data["sdp"]
    media = [line for line in sdp.splitlines() if line.startswith("m=")]
    if data["type"] != kind or len(media) != 1 or not media[0].startswith("m=application "):
        raise ValueError("expected a single WebRTC data channel transport")
    return RTCSessionDescription(sdp=sdp, type=kind)


class Tunnel(asyncio.DatagramProtocol):
    """One local QUIC peer, one unreliable data channel, bounded send queue."""

    def __init__(self):
        self.peer = None
        self.channel = None
        self.ready = asyncio.Event()
        self.closed = asyncio.Event()

    def connection_made(self, transport):
        self.transport = transport

    def attach(self, channel):
        if (self.channel or channel.label != LABEL or channel.ordered
                or channel.maxRetransmits != 0):
            channel.close()
            return
        self.channel = channel
        channel.on("message", self.from_remote)
        channel.on("close", self.closed.set)
        channel.on("open", self.ready.set)
        if channel.readyState == "open":
            self.ready.set()

    def from_remote(self, data):
        if self.peer and isinstance(data, bytes) and 0 < len(data) <= 65507:
            self.transport.sendto(data, self.peer)

    def datagram_received(self, data, addr):
        if self.peer is None:
            self.peer = addr
        channel = self.channel
        if (addr == self.peer and channel and channel.readyState == "open"
                and channel.bufferedAmount < 256 * 1024):
            channel.send(data)


async def listen(child, tunnel):
    # Pin the receiver's own ephemeral socket before any remote traffic.
    while line := await child.stderr.readline():
        if line.startswith(b"Listening on 127.0.0.1:"):
            tunnel.peer = (HOST, int(line.rsplit(b":", 1)[1]))
            return
    raise RuntimeError("receiver could not start, check pairing and key storage")


async def progress(child):
    while line := await child.stderr.readline():
        sys.stderr.buffer.write(line)
        sys.stderr.flush()


async def run(args):
    servers = [RTCIceServer(urls=args.stun)] if args.stun else []
    pc = RTCPeerConnection(RTCConfiguration(iceServers=servers))
    loop = asyncio.get_running_loop()
    transport, tunnel = await loop.create_datagram_endpoint(Tunnel, local_addr=(HOST, 0))
    command = [args.cli]
    if args.portable:
        command.extend(["--portable", args.portable])
    check = await asyncio.create_subprocess_exec(
        *command, "verify", args.peer, stdout=asyncio.subprocess.DEVNULL)
    if await check.wait():
        transport.close()
        await pc.close()
        raise RuntimeError("unpaired device")
    child = None
    tasks = []
    offer = args.signals / "offer.json"
    answer = args.signals / "answer.json"
    args.signals.mkdir(mode=0o700, parents=True, exist_ok=True)

    @pc.on("connectionstatechange")
    def state():
        if pc.connectionState in ("failed", "closed"):
            tunnel.closed.set()

    try:
        if answer.exists():
            raise ValueError("use a fresh signaling directory")
        if args.action == "send":
            tunnel.attach(pc.createDataChannel(LABEL, ordered=False, maxRetransmits=0))
            await pc.setLocalDescription(await pc.createOffer())
            publish(offer, pc.localDescription)
            remote = await asyncio.wait_for(read_signal(answer, "answer"), 300)
            await pc.setRemoteDescription(remote)
        else:
            remote = await asyncio.wait_for(read_signal(offer, "offer"), 300)
            child = await asyncio.create_subprocess_exec(
                *command, "receive", args.peer, args.output, "--hidden", "--bind",
                HOST + ":0", stderr=asyncio.subprocess.PIPE)
            await asyncio.wait_for(listen(child, tunnel), 15)
            tasks.append(asyncio.create_task(progress(child)))
            pc.on("datachannel", tunnel.attach)
            await pc.setRemoteDescription(remote)
            await pc.setLocalDescription(await pc.createAnswer())
            publish(answer, pc.localDescription)

        await asyncio.wait_for(tunnel.ready.wait(), 60)
        if args.action == "send":
            port = transport.get_extra_info("sockname")[1]
            child = await asyncio.create_subprocess_exec(
                *command, "send", args.peer, f"{HOST}:{port}", "--", *args.paths)
        done = asyncio.create_task(child.wait())
        closed = asyncio.create_task(tunnel.closed.wait())
        tasks.extend([done, closed])
        await asyncio.wait([done, closed], return_when=asyncio.FIRST_COMPLETED)
        if await asyncio.wait_for(done, 5):
            raise RuntimeError("QUIC transfer failed")
        await asyncio.sleep(.5)
    finally:
        for task in tasks:
            task.cancel()
        if child and child.returncode is None:
            child.kill()
            await child.wait()
        transport.close()
        await pc.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--signals", type=Path, required=True)
    parser.add_argument("--cli", default="ciphershare")
    parser.add_argument("--portable", help="explicitly select unencrypted file identity")
    parser.add_argument("--stun", help="optional trusted stun:host:port URL")
    subs = parser.add_subparsers(dest="action", required=True)
    send = subs.add_parser("send")
    send.add_argument("peer")
    send.add_argument("paths", nargs="+")
    receive = subs.add_parser("receive")
    receive.add_argument("peer")
    receive.add_argument("output")
    args = parser.parse_args()
    if args.stun and not args.stun.startswith("stun:"):
        parser.error("expected stun:host:port")
    try:
        asyncio.run(run(args))
    except (TimeoutError, KeyboardInterrupt):
        sys.exit("WebRTC session cancelled or timed out")
    except Exception as exc:
        sys.exit(f"WebRTC failed ({type(exc).__name__}). Check signaling, pairing and connectivity.")


if __name__ == "__main__":
    main()
