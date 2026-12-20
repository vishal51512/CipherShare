"""Use two real WebRTC processes, a fresh local signaling directory and two CLIs."""
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile

cli = Path(os.getenv("CIPHERSHARE", "target/debug/ciphershare")).resolve()
adapter = Path("scripts/webrtc.py").resolve()


def local(user, *args):
    return sp.check_output([cli, "--portable", user, *args], text=True).splitlines()


with tempfile.TemporaryDirectory() as tmp:
    os.chdir(tmp)
    a, ac = local("alice", "identity")
    b, bc = local("bob", "identity")
    local("alice", "pair", bc, b)
    local("bob", "pair", ac, a)
    data = os.urandom(1024 * 1024 + 55)
    Path("folder").mkdir()
    Path("folder/file").write_bytes(data)
    cmd = [sys.executable, adapter, "--signals", "signals", "--cli", cli, "--portable"]
    receiver = sp.Popen([*cmd, "bob", "receive", a, "out"])
    try:
        sp.run([*cmd, "alice", "send", b, "folder"], check=True, timeout=90)
        assert receiver.wait(timeout=10) == 0
        assert Path("out/folder/file").read_bytes() == data
        assert len(local("bob", "history")) == 1
        print("WebRTC transfer passed")
    finally:
        receiver.kill()
        receiver.wait()
