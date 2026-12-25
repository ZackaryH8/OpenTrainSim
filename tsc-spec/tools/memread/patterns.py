#!/usr/bin/env python3
"""Reads junction patterns out of the running game's memory (Linux, through /proc).

Finds every cTurnoutPattern, c3WayPattern, cSingleSlipPattern, cDoubleSlipPattern and
cCrossingPattern by the vtable at the start of the object, and prints its render rules pointer
(offset 0x28, `cPattern::getRules`) and, when there is one, the first 12 dwords it points to.
Needs the game running with a route loaded and permission to read its memory
(same user and `kernel.yama.ptrace_scope` 0, or a game that allows it).
Usage: patterns.py [pid]
"""
import re, struct, subprocess, sys

IMAGE = 0x180000000
VTABLES = {
    "cCrossingPattern": 0x181288A60,
    "cSingleSlipPattern": 0x181289308,
    "cDoubleSlipPattern": 0x181289DF0,
    "cTurnoutPattern": 0x18128B480,
    "c3WayPattern": 0x18128BA18,
}

def pid():
    if len(sys.argv) > 1:
        return int(sys.argv[1])
    out = subprocess.run(["pgrep", "-f", "RailWorks64.exe"], capture_output=True, text=True).stdout.split()
    if not out:
        sys.exit("game not running")
    return int(out[-1])

def main():
    p = pid()
    maps = open(f"/proc/{p}/maps").read().splitlines()
    base = None
    for line in maps:
        if "GameManagerVC64.dll" in line:
            base = int(line.split("-")[0], 16)
            break
    if base is None:
        sys.exit("GameManagerVC64.dll not mapped")
    wanted = {base + (v - IMAGE): name for name, v in VTABLES.items()}
    print(f"pid {p}, GameManagerVC64.dll at {base:#x}")
    mem = open(f"/proc/{p}/mem", "rb", 0)
    found = {}
    scanned = 0
    for line in maps:
        m = re.match(r"([0-9a-f]+)-([0-9a-f]+) (\S+)", line)
        if not m or "w" not in m.group(3) or "GameManager" in line and "dll" in line.split()[-1]:
            continue
        lo, hi = int(m.group(1), 16), int(m.group(2), 16)
        if hi - lo > 1 << 31:
            continue
        pos = lo
        while pos < hi:
            size = min(hi - pos, 1 << 24)
            try:
                mem.seek(pos)
                data = mem.read(size)
            except (OSError, ValueError):
                break
            scanned += len(data)
            for off in range(0, len(data) - 0x30, 8):
                v = struct.unpack_from("<Q", data, off)[0]
                if v in wanted:
                    rules = struct.unpack_from("<Q", data, off + 0x28)[0] if off + 0x30 <= len(data) else None
                    found.setdefault(wanted[v], []).append((pos + off, rules))
            pos += size
    for name, items in sorted(found.items()):
        nulls = sum(1 for _, r in items if r == 0)
        print(f"{name}: {len(items)} objects, {nulls} with no rules")
        for addr, rules in items[:5]:
            print(f"  {addr:#x} rules={rules:#x}" if rules is not None else f"  {addr:#x}")
            if rules:
                try:
                    mem.seek(rules)
                    d = mem.read(48)
                    print("   ", struct.unpack("<12I", d), struct.unpack("<12f", d))
                except (OSError, ValueError) as e:
                    print("    unreadable", e)
    print(f"scanned {scanned >> 20} MiB")
    if not found:
        print("no patterns found")

main()
