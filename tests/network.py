"""Exercise relay, hole punching and live QUIC packet corruption on loopback."""
import os
from pathlib import Path
import socket
import subprocess as sp
import tempfile
import threading

binary = Path(os.environ.get("CIPHERSHARE", "target/debug/ciphershare")).resolve()
host = os.environ.get("CIPHERSHARE_TEST_IP", "127.0.0.1")


def cmd(who, *args):
    return [binary, "--portable", who, *args]


def run(*args):
    return sp.check_output(cmd(*args), timeout=20, text=True).splitlines()


def udp(port=0):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind((host, port))
    return s


def relay_case(punch):
    relay = sp.Popen([binary, "relay", host+":0", host, host], stderr=sp.PIPE, text=True)
    address = relay.stderr.readline().split()[-1]
    opts = ["--punch"] if punch else []
    name = "direct" if punch else "forwarded"
    recv = sp.Popen(cmd("b", "receive", a, name, "--bind", host+":0",
                        "--relay", address, *opts))
    try:
        run("a", "send", b, address, "payload", "--relay", *opts)
        assert recv.wait(timeout=8) == 0
        assert Path(name, "payload").read_bytes() == payload
    finally:
        recv.kill()
        relay.kill()
        relay.wait()


def fallback_case():
    """Replace only the sender's rendezvous hint with a silent UDP socket."""
    relay = sp.Popen([binary, "relay", host+":0", host, host], stderr=sp.PIPE, text=True)
    address = relay.stderr.readline().split()[-1]
    server = (host, int(address.split(":")[-1]))
    recv = sp.Popen(cmd("b", "receive", a, "fallback", "--bind", host+":0",
                        "--relay", address, "--punch"))
    stopped = threading.Event()
    with udp() as proxy, udp() as silent:
        proxy.settimeout(.2)
        def forward():
            client = None
            while not stopped.is_set():
                try:
                    data, source = proxy.recvfrom(65535)
                except TimeoutError:
                    continue
                if source == server:
                    if data.startswith(b"CSR1"):
                        data = f"CSR1{host}:{silent.getsockname()[1]}".encode()
                    proxy.sendto(data, client)
                elif data != b"\0":
                    client = source
                    proxy.sendto(data, server)
        thread = threading.Thread(target=forward,daemon=True)
        thread.start()
        try:
            output = sp.run(cmd("a", "send", b, f"{host}:{proxy.getsockname()[1]}",
                                "payload", "--relay", "--punch"),
                            text=True, capture_output=True, timeout=30)
            assert output.returncode == 0 and "Retrying via relay" in output.stderr, output.stderr
            assert recv.wait(timeout=10)==0
            assert Path("fallback/payload").read_bytes()==payload
            assert len(run("b","history"))==4
        finally:
            stopped.set()
            thread.join(1)
            recv.kill()
            recv.wait()
            relay.kill()
            relay.wait()


def tamper():
    recv = sp.Popen(cmd("b", "receive", a, "tampered", "--bind", host+":0", "--hidden"),
                    stderr=sp.PIPE, text=True)
    recv.stderr.readline()
    receiver = (host, int(recv.stderr.readline().split(":")[-1]))
    modified = []
    observed = []
    with udp() as sock:
        sock.settimeout(0.25)
        def proxy():
            sender = None
            while recv.poll() is None:
                try:
                    data, source = sock.recvfrom(65535)
                except TimeoutError:
                    continue
                observed.append(data)
                if source == receiver:
                    sock.sendto(data, sender)
                else:
                    sender = source
                    if len(data)>800 and data[0]&128 == 0 and not modified:
                        sock.sendto(data[:-1]+bytes([data[-1]^1]),receiver)
                        modified.append(data)
                        continue
                    sock.sendto(data,receiver)
                    if len(data)>800 and data[0]&128 == 0:
                        sock.sendto(data,receiver)
        thread = threading.Thread(target=proxy,daemon=True)
        thread.start()
        try:
            run("a","send",b,host+":"+str(sock.getsockname()[1]),"payload")
            assert recv.wait(timeout=8)==0
            thread.join(timeout=1)
            assert modified
            assert not any(b"payload" in packet or payload[:64] in packet for packet in observed)
            assert Path("tampered/payload").read_bytes()==payload
            assert len(run("b","history"))==3
        finally:
            recv.kill()


with tempfile.TemporaryDirectory() as d:
    os.chdir(d)
    a,ac=run("a","identity")
    b,bc=run("b","identity")
    run("a","pair",bc,b)
    run("b","pair",ac,a)
    payload=os.urandom(256*1024)
    Path("payload").write_bytes(payload)
    relay_case(False)
    relay_case(True)
    tamper()
    fallback_case()
    print("Relay, direct, automatic fallback and packet tests passed")
