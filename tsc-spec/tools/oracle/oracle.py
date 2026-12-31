#!/usr/bin/env python3
"""MCP server (stdio) around oracle.exe: the game DLL under Wine, without the game."""
import json
import os
import select
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXE = HERE / "target/x86_64-pc-windows-msvc/release/oracle.exe"
DATA = Path.home() / ".local/share/opentrainsim-oracle"
STEAM = Path.home() / ".local/share/Steam"
ENV = dict(os.environ, WINEPREFIX=str(DATA / "prefix"), WINEDEBUG="-all")

worker = None
buffer = b""


def stop():
    global worker, buffer
    if worker:
        worker.kill()
        worker.wait()
    worker, buffer = None, b""


def answer(timeout):
    """The next protocol line from the worker, or an error if it died or hung."""
    global buffer
    end = time.monotonic() + timeout
    printed = []
    while True:
        while b"\n" in buffer:
            line, buffer = buffer.split(b"\n", 1)
            if b"\x01" in line:
                out = json.loads(line.split(b"\x01", 1)[1])
                if printed:
                    out["printed"] = printed[-20:]
                return out
            printed.append(line.decode(errors="replace").rstrip())
        left = end - time.monotonic()
        if left <= 0 or not select.select([worker.stdout], [], [], left)[0]:
            return {"error": f"no answer in {timeout} s", "printed": printed[-20:]}
        data = os.read(worker.stdout.fileno(), 65536)
        if not data:
            return {"error": f"the process ended (code {worker.wait()})", "printed": printed[-20:]}
        buffer += data


def start():
    global worker
    if not EXE.exists():
        raise RuntimeError(f"not built: run cargo xwin build --release in {HERE}")
    prefix = DATA / "prefix"
    if not (prefix / "system.reg").exists():
        prefix.mkdir(parents=True, exist_ok=True)
        subprocess.run(["wineboot", "-i"], env=ENV, check=True, capture_output=True, timeout=600)
    drive = prefix / "dosdevices/s:"
    if not drive.is_symlink():
        drive.symlink_to(STEAM)
    worker = subprocess.Popen(
        ["wine", str(EXE)], env=ENV, cwd=STEAM / "steamapps/common/RailWorks",
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    )
    first = answer(120)
    if "loaded" not in first:
        stop()
        raise RuntimeError(json.dumps(first))


def run(steps, timeout):
    if worker is None or worker.poll() is not None:
        stop()
        start()
    worker.stdin.write(json.dumps(steps).encode() + b"\n")
    worker.stdin.flush()
    out = answer(timeout)
    if "results" not in out:
        stop()
        out["note"] = "process stopped: allocations, names and stubs are gone"
    return out


RUN_HELP = """Run the original game's code (GameManagerVC64.dll, no game running) to check an IDA finding.
`steps` run in order and stop at the first error; names, memory and stubs stay until reset or a crash.
Addresses are IDA addresses ("0x18104b930"), "$name" or "$name+0x10". Types: u8 i8 u16 i16 u32 i32 u64 i64 f32 f64 ptr cstr hex.
 {"op":"alloc","size":256,"as":"obj"}              zeroed, 16-byte aligned
 {"op":"write","at":"$obj+8","type":"f32","value":1.5}   value may be a list
 {"op":"read","at":"$obj","type":"f32","count":4}
 {"op":"call","fn":"0x180...","args":["$obj",3,{"f32":2.5},{"cstr":"x"}],"ret":"f32","as":"r"}
     ret: void bool i32 u32 i64 u64 ptr f32 f64 cstr. Up to 16 args, Windows x64 order (this first;
     a struct returned by value is a pointer argument).
 {"op":"stub","fn":"0x180...","ret":{"f32":1.0}}    make a function just return; needs 16 bytes of code
 {"op":"unstub","fn":"0x180..."}
Only the DLL's own static initialisers have run: there is no world, renderer or loaded route, so build
the objects a function reads (and fake vtables from alloc + write ptr) or stub what it calls.
A crash answers with the faulting IDA address and stack."""

TOOLS = [
    {
        "name": "run",
        "description": RUN_HELP,
        "inputSchema": {
            "type": "object",
            "properties": {
                "steps": {"type": "array", "items": {"type": "object"}},
                "timeout": {"type": "number", "description": "seconds, default 30"},
            },
            "required": ["steps"],
        },
    },
    {
        "name": "reset",
        "description": "Stop the process; the next run starts with a fresh copy of the DLL.",
        "inputSchema": {"type": "object", "properties": {}},
    },
]


def call(name, args):
    if name == "reset":
        stop()
        return {"ok": True}
    if name == "run":
        return run(args["steps"], args.get("timeout", 30))
    raise RuntimeError(f"no tool {name}")


def handle(method, params):
    if method == "initialize":
        return {
            "protocolVersion": params.get("protocolVersion", "2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "tsc-oracle", "version": "0.1.0"},
        }
    if method == "tools/list":
        return {"tools": TOOLS}
    if method == "tools/call":
        try:
            out = call(params["name"], params.get("arguments") or {})
            failed = "error" in out or "crash" in out
        except Exception as e:
            stop()
            out, failed = {"error": str(e)}, True
        return {"content": [{"type": "text", "text": json.dumps(out)}], "isError": failed}
    if method == "ping":
        return {}
    return None


def main():
    for line in sys.stdin:
        msg = json.loads(line)
        if "id" not in msg:
            continue
        result = handle(msg.get("method"), msg.get("params") or {})
        reply = {"jsonrpc": "2.0", "id": msg["id"]}
        if result is None:
            reply["error"] = {"code": -32601, "message": "unknown method"}
        else:
            reply["result"] = result
        print(json.dumps(reply), flush=True)
    stop()


if __name__ == "__main__":
    main()
