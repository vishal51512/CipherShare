"""Measure one complete transfer including connection, verification and close on Linux."""
from pathlib import Path
import subprocess as sp
import tempfile
import time
import resource
import os

binary=Path(os.getenv("CIPHERSHARE","target/debug/ciphershare")).resolve()
mib=int(os.getenv("MIB","64"))


def cmd(profile,*args):
    return [binary,"--portable",profile,*args]


def call(*args):
    return sp.check_output(cmd(*args),text=True).splitlines()


with tempfile.TemporaryDirectory() as tmp:
    os.chdir(tmp)
    a,ac=call("a","identity")
    b,bc=call("b","identity")
    call("a","pair",bc,b)
    call("b","pair",ac,a)
    with open("payload","wb") as f:
        for _ in range(mib):
            f.write(os.urandom(2**20))
    proc=sp.Popen(cmd("b","receive",a,"out","--bind","127.0.0.1:0","--hidden"),
                  stderr=sp.PIPE,text=True)
    proc.stderr.readline()
    addr=proc.stderr.readline().split()[-1]
    start=time.monotonic()
    try:
        sp.run(cmd("a","send",b,addr,"payload"),check=True,stderr=sp.DEVNULL,timeout=180)
        proc.communicate(timeout=10)
        assert proc.returncode==0
        seconds=time.monotonic()-start
        print(f"{mib} MiB / {seconds:.3f} s = {mib/seconds:.2f} MiB/s")
        print("Max individual child RSS (KiB)",resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
    finally:
        proc.kill()
