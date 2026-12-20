"""Separate opt-in smoke test for machines with multicast-capable interfaces."""
from pathlib import Path
import subprocess as sp
import tempfile
import os

binary = Path(os.getenv("CIPHERSHARE", "target/debug/ciphershare")).resolve()
with tempfile.TemporaryDirectory() as d:
    os.chdir(d)
    peer, code = sp.check_output([binary, "--portable", "a", "identity"], text=True).splitlines()
    cmd = [binary, "--portable", "b"]
    sp.check_call(cmd + ["pair", code, peer])
    listener = sp.Popen(cmd + ["receive", peer, "out", "--bind", "0.0.0.0:0"],
                        stderr=sp.PIPE, text=True)
    try:
        listener.stderr.readline()
        port = listener.stderr.readline().strip().split(":")[-1]
        results = sp.check_output([binary, "discover"], text=True, timeout=8)
        assert any(s.endswith(":"+port) for s in results.splitlines()), "No advertisement found"
        print("mDNS discovery passed")
    finally:
        listener.kill()
        listener.wait()
