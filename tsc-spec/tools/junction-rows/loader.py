"""Fetches decompiled helpers and constants from the IDA session, with a local cache (never committed)."""
import os, re, struct, json
import ida, cint2

RAW = os.path.join(os.path.dirname(os.path.abspath(__file__)), "raw")
os.makedirs(RAW, exist_ok=True)

def addr_of(name):
    m = re.fullmatch(r"sub_([0-9A-Fa-f]+)", name)
    if m: return int(m.group(1), 16)
    r = ida.call("lookup_funcs", {"queries": [name]})["result"]["structuredContent"]["result"][0]
    if r.get("fn"): return int(r["fn"]["addr"], 16)
    return None

def raw(name):
    a = addr_of(name)
    if a is None: return None
    path = os.path.join(RAW, "%x.c" % a)
    if not os.path.exists(path): ida.dec(a, path)
    return open(path).read()

SKIP = {"sub_180940860", "sub_1809408E0", "sub_1809408F0", "sub_180729E20", "sub_18072CA90", "sub_18086D8B0",
        "sub_180A6A9D0", "sub_1809DB510", "sub_180A5D700", "sub_180A3A300"}

def loader(name):
    if not (name.startswith("sub_") or "::" in name) or name in SKIP or name.startswith("sub_180A7"): return None
    try:
        text = raw(name)
        if text is None: return None
        return cint2.parse(text)
    except SyntaxError as e:
        print("PARSE FAIL", name, e); return None

_g = {}
def globals_reader(n):
    m = re.fullmatch(r"(flt|dword|byte|qword|xmmword|word|unk|off|stru|asc)_([0-9A-Fa-f]+)", n)
    kind, a = m.group(1), int(m.group(2), 16)
    if kind not in ("flt", "dword", "byte"): return cint2.F.c(0)
    size = 1 if kind == "byte" else 4
    r = ida.call("get_bytes", {"regions": [{"addr": hex(a), "size": size}]})["result"]["structuredContent"]["result"][0]
    b = bytes(int(t, 16) for t in r["data"].split())
    if kind == "byte": return b[0]
    f = struct.unpack("<f", b)[0]
    i = struct.unpack("<i", b)[0]
    if kind == "flt" or (f == f and 1e-6 < abs(f) < 1e7): return cint2.F.c(f)
    return i
