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

class Formulas:
    """Writes formulas after their operands; parts used more than once become `d` lines, asked for as `D3`."""
    def __init__(self, xings):
        self.xings = xings
        self.memo, self.keys, self.nodes, self.uses, self.names, self.defs = {}, {}, [], {}, {}, []

    def node(self, e):
        """The number of an expression; equal expressions have the same one."""
        got = self.memo.get(id(e))
        if got is not None: return got[0]
        t = e[0]
        if t in ("k", "v", "found"): key = (t, e[1])
        elif t == "turn": key = (t, self.node(e[2]), e[1])
        else:
            kids = [self.node(x) for x in e[1:]]
            key = self.simple(t, kids)
        n = self.intern(key)
        self.memo[id(e)] = (n, e)
        return n

    def intern(self, key):
        if isinstance(key, int): return key
        if key not in self.keys:
            self.keys[key] = len(self.nodes); self.nodes.append(key)
        return self.keys[key]

    def simple(self, t, k):
        """Conditions with parts that cannot matter left out."""
        if t in ("and", "or"):
            a, b = k
            if a == b: return a
            stop, go = (0.0, 1.0) if t == "and" else (1.0, 0.0)
            for x, y in ((a, b), (b, a)):
                if self.nodes[x] == ("k", go): return y
                if self.nodes[x] == ("k", stop): return x
                if self.nodes[x] == ("not", y): return ("k", stop)
        if t == "not" and self.nodes[k[0]][0] == "not": return self.nodes[k[0]][1]
        if t == "sel" and k[1] == k[2]: return k[1]
        return (t, *k)

    def kids(self, n):
        key = self.nodes[n]
        if key[0] == "turn": return key[1:2]
        return () if key[0] in ("k", "v", "found") else key[1:]

    def count(self, n):
        self.uses[n] = self.uses.get(n, 0) + 1
        if self.uses[n] == 1:
            for k in self.kids(n): self.count(k)

    def write(self, n, out, top=False, share=True):
        if n in self.names: out.append("D%d" % self.names[n]); return out
        key = self.nodes[n]; t = key[0]
        if share and not top and self.uses[n] > 1 and self.kids(n) and t != "neg":
            part = self.write(n, [], True)
            self.names[n] = len(self.defs); self.defs.append(" ".join(part))
            out.append("D%d" % self.names[n]); return out
        if t == "k": out.append(repr(float(key[1])))
        elif t == "v": out.append(sym(key[1]))
        elif t == "found": out.append("F%d" % (key[1] - 1))
        elif t == "turn":
            line, c, kind = key[2]
            assert kind == ("wall" if self.xings[c]["flag"] == 0 else "sq"), "a crossing's second plane"
            self.write(key[1], out, share=share); out.append("T%d:%d" % (PROF[line], c - 1))
        else:
            for k in key[1:]: self.write(k, out, share=share)
            out.append("?" if t == "sel" else BIN.get(t) or UN[t])
        return out

def running(row):
    """+1/-1 when the piece is the line's own rail on that side, whole and straight."""
    lat, dl = row["lat0"].e, row["dlat"].e
    if dl != ("k", 0.0): return None
    if lat == ("v", "h", False): return 1
    if lat == ("neg", ("v", "h", False)): return -1
    return None

def text(it, title):
    f = Formulas(it.xings)
    crossings, pieces = [], []
    for c in sorted(it.xings):
        x = it.xings[c]
        wall = "n" if x["flag"] is None else ("w" if x["flag"] == 0 else "s")
        if x["back"]: wall += "<"
        crossings.append(("c %d %d %s" % (PROF[x["a"]], PROF[x["b"]], wall), [f.node(x["oa"]), f.node(x["ob"])]))
    for r in it.rows:
        en = r["en"]
        st = r["start"]
        start = "n"
        if en and st and getattr(st, "kind", "zero") != "zero":
            # `q`: the square plane of a crossing whose own plane is the bisector.
            square = st.kind == "sq" and it.xings[st.cid]["flag"] == 0
            start = "%d%s%s" % (st.cid - 1, "q" if square else "", "!" if st.neg else "")
        when = ("k", 1.0)
        for g in r["guard"]:
            when = ("and", when, ("k", float(g)) if isinstance(g, (int, float)) else g)
        # A blade has a turn for each state of the pattern; it is open where that is not nothing.
        turns = r.get("angles")
        # `o` has its tip where the piece starts and turns about its end, `x` the other way round.
        end = "x" if "pivot" in r and r["pivot"].e == r["d0"].e else "o"
        opens = "-" if turns is None else end + "".join(str(s) for s in sorted(turns) if turns[s].e != ("k", 0.0))
        en = ("k", float(en)) if isinstance(en, (int, float)) else en
        pieces.append(("p %d %s %s %s" % (PROF[r["prof"]], {None: ".", 1: "+", -1: "-"}[running(r)], start, opens),
                       [f.node(e) for e in (r["d0"].e, r["d1"].e, r["lat0"].e, r["dlat"].e, en, when)]))
    pieces = [p for p in pieces if f.nodes[p[1][-1]] != ("k", 0.0)]
    for _, nodes in pieces:
        for n in nodes: f.count(n)
    lines = ["# %s: crossings (c), shared formulas (d) and pieces (p)" % title,
             "# written by tools/junction-rows/gen.py, see junction/rowtext.rs"]
    def written(head, nodes, share=True):
        parts = [" ".join(f.write(n, [], share=share)) for n in nodes]
        return " ; ".join([head] + parts)
    lines += [written(*c, share=False) for c in crossings]
    rows = [written(*p) for p in pieces]
    lines += ["d " + d for d in f.defs] + rows
    return "\n".join(lines) + "\n"
