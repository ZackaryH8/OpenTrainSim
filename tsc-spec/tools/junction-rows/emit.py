"""Writes the rows of a builder run as a `*.rows` text table (read by junction/rowtext.rs)."""
import re

PROF = {"profile": 0, "a2": 1, "a3": 2, "a4p": 3}
BIN = {"add": "+", "sub": "-", "mul": "*", "div": "/", "max": "max", "min": "min", "lt": "<", "le": "<=",
       "gt": ">", "ge": ">=", "eq": "==", "ne": "!=", "and": "&", "or": "|"}
UN = {"neg": "neg", "sqrt": "sqrt", "abs": "abs", "not": "!"}
FIXED = {"h": "h", "r1": "r1", "g": "g", "e2": "e2", "o2": "o2", "g2": "g2", "w": "w"}

def sym(name):
    m = re.fullmatch(r"X(\d+)([ab])", name)
    if m: return "X%s%d" % (m.group(2), int(m.group(1)) - 1)
    m = re.fullmatch(r"B(\d+)", name)
    if m: return "B%d" % int(m.group(1))
    m = re.fullmatch(r"len_(\w+)", name)
    if m: return "L%d" % PROF[m.group(1)]
    return FIXED[name]

def rpn(e, out):
    t = e[0]
    if t == "k": out.append(repr(float(e[1])))
    elif t == "v": out.append(sym(e[1]))
    elif t == "found": out.append("F%d" % (e[1] - 1))
    elif t in BIN: rpn(e[1], out); rpn(e[2], out); out.append(BIN[t])
    elif t in UN: rpn(e[1], out); out.append(UN[t])
    elif t == "sel": rpn(e[1], out); rpn(e[2], out); rpn(e[3], out); out.append("?")
    else: raise ValueError(e)
    return out

def ops(e):
    return " ".join(rpn(e, []))

def running(row):
    """+1/-1 when the piece is the line's own rail on that side, whole and straight."""
    lat, dl = row["lat0"].e, row["dlat"].e
    if dl != ("k", 0.0): return None
    if lat == ("v", "h", False): return 1
    if lat == ("neg", ("v", "h", False)): return -1
    return None

def text(it, title, drop=None):
    L = ["# %s: crossings (c) and pieces (p); written by tools/junction-rows/gen.py, see junction/rowtext.rs" % title]
    for c in sorted(it.xings):
        x = it.xings[c]
        wall = "n" if x["flag"] is None else ("w" if x["flag"] == 0 else "s")
        L.append("c %d %d %s ; %s ; %s" % (PROF[x["a"]], PROF[x["b"]], wall, ops(x["oa"]), ops(x["ob"])))
    for r in it.rows:
        if drop and drop(r): continue
        en = r["en"]
        enx = ("k", float(en)) if isinstance(en, (int, float)) else en
        st = r["start"]
        start = "n"
        if st and hasattr(st, "kind") and st.kind != "zero":
            start = "%d%s" % (st.cid - 1, "!" if st.neg else "")
        run = running(r)
        cond = None
        for g in (r.get("guard") or []):
            g = ("k", float(g)) if isinstance(g, (int, float)) else g
            cond = g if cond is None else ("and", cond, g)
        L.append("p %d %s %s ; %s ; %s ; %s ; %s ; %s ; %s" % (
            PROF[r["prof"]], {None: ".", 1: "+", -1: "-"}[run], start, ops(r["d0"].e), ops(r["d1"].e),
            ops(r["lat0"].e), ops(r["dlat"].e), ops(enx), "" if cond is None else ops(cond)))
    return "\n".join(L) + "\n"
