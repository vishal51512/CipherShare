"""Run against a built CLI, using private disposable profiles."""
import os
import subprocess as sp
import tempfile
import time
from pathlib import Path

binary = Path(os.environ.get("CIPHERSHARE", "target/debug/ciphershare")).resolve()


def command(user, *args):
    return [binary, "--portable", user, *args]


def cli(*args, success=True):
    result = sp.run(command(*args), capture_output=True, text=True, timeout=90)
    assert (result.returncode == 0) == success, result.stderr
    return result.stdout.splitlines()


def listener():
    proc = sp.Popen(command("bob", "receive", alice, "out", "--bind",
                            "127.0.0.1:0", "--hidden"), stderr=sp.PIPE, text=True)
    assert "pause" in proc.stderr.readline()
    address = proc.stderr.readline().strip()
    assert address.startswith("Listening"), address
    return proc, address.split()[-1]


def transfer(*paths, success=True):
    receiver, address = listener()
    try:
        cli("alice", "send", bob, address, *paths, success=success)
        _, err = receiver.communicate(timeout=10)
        assert (receiver.returncode == 0) == success, err
    finally:
        receiver.kill()


with tempfile.TemporaryDirectory() as tmp:
    os.chdir(tmp)
    alice, ac = cli("alice", "identity")
    bob, bc = cli("bob", "identity")
    cli("alice", "pair", bc, alice, success=False)
    cli("alice", "pair", bc, bob)
    cli("bob", "pair", ac, alice)
    assert cli("alice", "verify", bob) == [bob]
    assert cli("bob", "trusted") == [alice]
    Path("tree/旅行/empty").mkdir(parents=True)
    Path("zero").touch()
    data = os.urandom(2**20 + 15)
    Path("tree/旅行/data").write_bytes(data)
    transfer("tree", "zero")
    assert Path("out/zero").stat().st_size == 0
    assert Path("out/tree/旅行/empty").is_dir()
    dst = Path("out/tree/旅行/data")
    assert dst.read_bytes() == data
    transfer("tree")
    dst.write_bytes(b"x"*len(data))
    transfer("tree", success=False)
    assert dst.read_bytes() == b"x"*len(data)
    assert len(cli("bob", "history")) == 2
    receiver, address = listener()
    cli("eve", "pair", bc, bob)
    cli("eve", "send", bob, address, "zero", success=False)
    assert receiver.poll() is None
    size = int(os.environ.get("MIB", "32")) * 2**20
    with open("big", "wb") as stream:
        stream.truncate(size)
    sender = sp.Popen(command("alice", "send", bob, address, "big"),
                      stdin=sp.PIPE, stderr=sp.PIPE, text=True)
    try:
        deadline = time.monotonic() + 30
        while True:
            partial = next((p for p in Path("out/.ciphershare").glob("*/*")
                            if p.name != "lock" and p.stat().st_size > 0), None)
            if partial:
                break
            assert sender.poll() is None and time.monotonic() < deadline
            time.sleep(.005)
        sender.stdin.write("p\n")
        sender.stdin.flush()
        time.sleep(.5)
        assert sender.poll() is None
        sender.communicate("c\n", timeout=10)
        receiver.communicate(timeout=10)
        assert sender.returncode != 0 and receiver.returncode != 0
    finally:
        sender.kill()
        receiver.kill()
    assert not Path("out/big").exists()
    assert 0 < partial.stat().st_size < size
    with partial.open("r+b") as f:
        f.write(b"X")
    transfer("big", success=False)
    assert not Path("out/big").exists()
    with partial.open("r+b") as f:
        f.write(b"\x00")
    transfer("big")
    assert Path("out/big").stat().st_size == size
    assert not partial.exists()
    cli("alice", "forget", bob)
    cli("alice", "verify", bob, success=False)
    print("Two-process transfer tests passed")
