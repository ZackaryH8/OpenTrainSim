#!/usr/bin/env python3
"""Tiny interpreter for IDA pseudocode of the junction rail builders.

Runs a builder with symbolic block values and prints every addRailPiece/crossing call as a row.
usage: cint.py raw_file.c func_name  [name=value ...]
"""
import re, sys, math

# ---------------------------------------------------------------- symbolic floats
class S:
    def __init__(self, val, s=None, c=None):
        self.val = float(val)
        self.s = s if s is not None else repr(round(float(val), 6))
        if c is None:
            c = {} if s is None else ({s: 1.0} if re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", s) else None)
            if s is None and self.val != 0.0: c = {"1": self.val}
        self.c = c
    def __repr__(self): return self.s
    def _n(o): return o if isinstance(o, S) else S(o)
    @staticmethod
    def _comb(x, y, sy):
        if x is None or y is None: return None
        out = dict(x)
        for k, v in y.items(): out[k] = out.get(k, 0.0) + sy * v
        return {k: v for k, v in out.items() if v != 0.0}
    def __add__(a, b):
        b = S._n(b)
        if a.s == "0.0": return b
        if b.s == "0.0": return a
        return S(a.val + b.val, f"({a.s} + {b.s})", S._comb(a.c, b.c, 1))
    __radd__ = lambda a, b: S._n(b) + a
    def __sub__(a, b):
        b = S._n(b)
        if b.s == "0.0": return a
        return S(a.val - b.val, f"({a.s} - {b.s})", S._comb(a.c, b.c, -1))
    __rsub__ = lambda a, b: S._n(b) - a
    def __mul__(a, b):
        b = S._n(b)
        if a.s == "0.0" or b.s == "0.0": return S(0.0)
        if a.s == "1.0": return b
        if b.s == "1.0": return a
        c = None
        isconst = lambda x: x.c is not None and set(x.c) <= {"1"}
        if isconst(a) and b.c is not None: f = a.c.get("1", 0.0); c = {k: v * f for k, v in b.c.items()}
        elif isconst(b) and a.c is not None: f = b.c.get("1", 0.0); c = {k: v * f for k, v in a.c.items()}
        elif a.s == "(k10 - k9)" and b.s == "k14": c = {"T": 1.0}
        elif b.s == "(k10 - k9)" and a.s == "k14": c = {"T": 1.0}
        return S(a.val * b.val, f"{a.s}*{b.s}", c)
    __rmul__ = lambda a, b: S._n(b) * a
    def __truediv__(a, b):
        b = S._n(b)
        return S(a.val / b.val if b.val else 0.0, f"({a.s} / {b.s})", None)
    __rtruediv__ = lambda a, b: S._n(b) / a
    def __neg__(a): return S(-a.val, "0.0" if a.s == "0.0" else f"-{a.s}", None if a.c is None else {k: -v for k, v in a.c.items()})
    def __lt__(a, b): return a.val < float(b.val if isinstance(b, S) else b)
    def __le__(a, b): return a.val <= float(b.val if isinstance(b, S) else b)
    def __gt__(a, b): return a.val > float(b.val if isinstance(b, S) else b)
    def __ge__(a, b): return a.val >= float(b.val if isinstance(b, S) else b)
    def __eq__(a, b): return a.val == float(b.val if isinstance(b, S) else b)
    def __ne__(a, b): return not a == b
    def __bool__(a): return a.val != 0.0
    def __hash__(a): return hash(a.s)
    def __float__(a): return a.val

def val(x): return x.val if isinstance(x, S) else x

class Plane:
    def __init__(self, kind, cid=None, neg=False): self.kind, self.cid, self.neg = kind, cid, neg
    def negated(self): return Plane(self.kind, self.cid, not self.neg)
    def __repr__(self):
        if self.kind == "zero": return "-"
        return ("!" if self.neg else "") + f"{self.kind}{self.cid}"
    def __bool__(self): return self.kind != "zero"

# ---------------------------------------------------------------- tokens / parser
TOK = re.compile(r"\s*(?:(\"(?:[^\"\\]|\\.)*\")|(0x[0-9A-Fa-f]+|\d+\.\d*(?:[eE][-+]?\d+)?|\d+(?:[eE][-+]?\d+)?)(?:[uU]?[lL]{1,2}|[uU]|i64|ui64)?|([A-Za-z_][A-Za-z_0-9]*(?:::[A-Za-z_~][A-Za-z_0-9]*)*)|(->|<<|>>|<=|>=|==|!=|&&|\|\||\+\+|--|[-+*/%&|^~!<>=?:;,(){}\[\].]))")

def lex(src):
    out, pos = [], 0
    while pos < len(src):
        m = TOK.match(src, pos)
        if not m:
            if src[pos:].strip() == "": break
            raise SyntaxError(src[pos:pos + 40])
        pos = m.end()
        if m.group(1) is not None: out.append(("n", "0"))
        elif m.group(2) is not None: out.append(("n", m.group(2)))
        elif m.group(3) is not None: out.append(("i", m.group(3)))
        else: out.append(("p", m.group(4)))
    return out

TYPES = {"char","int","float","unsigned","signed","__int64","__int128","__m128","_BYTE","_DWORD","_QWORD","_OWORD","void","_UNKNOWN","double","__int8","__int16","__int32","_WORD","bool","const","struct","class","CAIAwarenessToPlayerHelper","Concurrency::details::UMSFreeThreadProxy"}

class P:
    def __init__(self, toks): self.t, self.i = toks, 0
    def peek(self, k=0): return self.t[self.i + k] if self.i + k < len(self.t) else ("e", "")
    def eat(self, v=None):
        tok = self.t[self.i]; self.i += 1
        if v is not None and tok[1] != v: raise SyntaxError(f"expected {v} got {tok} at {self.i}: {self.t[self.i-5:self.i+5]}")
        return tok
    def block(self):
        self.eat("{"); body = []
        while self.peek()[1] != "}": body.append(self.stmt())
        self.eat("}"); return ("block", body)
    def stmt(self):
        k, v = self.peek()
        if v == "{": return self.block()
        if v == "if":
            self.eat(); self.eat("("); c = self.expr(); self.eat(")")
            a = self.stmt(); b = None
            if self.peek()[1] == "else": self.eat(); b = self.stmt()
            return ("if", c, a, b)
        if v == "while": raise SyntaxError("while")
        if v == "goto": self.eat(); label = self.eat()[1]; self.eat(";"); return ("goto", label)
        if v == "return":
            self.eat()
            e = None if self.peek()[1] == ";" else self.expr()
            self.eat(";"); return ("return", e)
        if k == "i" and self.peek(1)[1] == ":" and v.startswith("LABEL"): self.eat(); self.eat(); return ("label", v)
        if v == ";": self.eat(); return ("nop",)
        if k == "i" and v in TYPES or (k == "i" and self.peek(1)[0] == "i" and self.peek(2)[1] in (";", "=") and v not in ("return",)):
            # declaration
            j = self.i
            while self.t[j][1] != ";": j += 1
            self.i = j + 1; return ("nop",)
        e = self.expr(); self.eat(";"); return ("expr", e)
    # expressions: precedence climbing
    BIN = [["||"], ["&&"], ["|"], ["^"], ["&"], ["==", "!="], ["<", ">", "<=", ">="], ["<<", ">>"], ["+", "-"], ["*", "/", "%"]]
    def expr(self): return self.assign()
    def assign(self):
        l = self.tern()
        if self.peek()[1] == "=":
            self.eat(); r = self.assign(); return ("assign", l, r)
        return l
    def tern(self):
        c = self.bin(0)
        if self.peek()[1] == "?":
            self.eat(); a = self.assign(); self.eat(":"); b = self.tern(); return ("tern", c, a, b)
        return c
    def bin(self, lvl):
        if lvl == len(self.BIN): return self.unary()
        l = self.bin(lvl + 1)
        while self.peek()[0] == "p" and self.peek()[1] in self.BIN[lvl]:
            op = self.eat()[1]; r = self.bin(lvl + 1); l = ("bin", op, l, r)
        return l
    def is_cast(self):
        if self.peek()[1] != "(": return False
        j = self.i + 1
        if self.t[j][0] == "i" and self.t[j][1] in TYPES:
            while self.t[j][1] != ")": j += 1
            return j
        return False
    def unary(self):
        k, v = self.peek()
        if v in ("++", "--") and k == "p":
            self.eat(); return self.unary()
        if v in ("-", "!", "~", "*", "&", "+") and k == "p":
            self.eat(); return ("un", v, self.unary())
        if v == "(":
            j = self.is_cast()
            if j:
                ty = " ".join(x[1] for x in self.t[self.i + 1:j]); self.i = j + 1
                return ("cast", ty, self.unary())
        return self.postfix()
    def postfix(self):
        e = self.primary()
        while True:
            v = self.peek()[1]
            if v == "(":
                self.eat(); args = []
                while self.peek()[1] != ")":
                    args.append(self.assign())
                    if self.peek()[1] == ",": self.eat()
                self.eat(")"); e = ("call", e, args)
            elif v == "[": self.eat(); i = self.expr(); self.eat("]"); e = ("idx", e, i)
            elif v in (".", "->"): self.eat(); n = self.eat()[1]; e = ("mem", e, n)
            elif v in ("++", "--"): self.eat(); e = ("post", v, e)
            else: return e
    def primary(self):
        k, v = self.eat()
        if k == "n":
            if v.lower().startswith("0x"): return ("int", int(v, 16))
            if "." in v or "e" in v.lower(): return ("flt", float(v))
            return ("int", int(v))
        if k == "i": return ("id", v)
        if v == "(":
            e = self.expr(); self.eat(")"); return e
        raise SyntaxError(f"primary {v}")

# ---------------------------------------------------------------- evaluator
class Ret(Exception): pass

class Interp:
    def __init__(self, code, params, mem):
        self.vars = dict(params); self.mem = mem; self.rows = []; self.cid = 0
        self.log = []
        ast = P(lex(code)).block() if False else None
    def ev(self, e):
        k = e[0]
        if k == "int": return e[1]
        if k == "flt": return S(e[1])
        if k == "id":
            n = e[1]
            if n in self.vars: return self.vars[n]
            if n.startswith("flt_") or n.startswith("dword_") or n.startswith("xmmword_") or n.startswith("byte_") or n.startswith("qword_"):
                return GLOB.get(n, S(0.0, n) if n[:3] in ("flt", "dwo") else 0)
            return 0
        if k == "cast": return self.ev(e[2])
        if k == "tern": return self.ev(e[2]) if val(self.ev(e[1])) else self.ev(e[3])
        if k == "assign": return self.assign(e[1], self.ev(e[2]))
        if k == "un":
            op = e[1]
            if op == "-": return -self.ev(e[2])
            if op == "+": return self.ev(e[2])
            if op == "!": return 0 if val(self.ev(e[2])) else 1
            if op == "~": return ~int(val(self.ev(e[2])))
            if op == "&": return ("ref", e[2], self.snap(e[2]))
            if op == "*": return self.load(self.ev(e[2]))
        if k == "bin":
            op = e[1]
            if op == "&&": return 1 if (val(self.ev(e[2])) and val(self.ev(e[3]))) else 0
            if op == "||": return 1 if (val(self.ev(e[2])) or val(self.ev(e[3]))) else 0
            a, b = self.ev(e[2]), self.ev(e[3])
            return self.binop(op, a, b)
        if k == "mem":
            return self.ev(e[1])  # .m128_f32 etc: same object
        if k == "idx":
            a = self.ev(e[1]); i = int(val(self.ev(e[2])))
            return a if i == 0 else S(0.0)
        if k == "call": return self.call(e)
        if k == "post": return 0
        raise ValueError(e)
    def snap(self, target):
        if target[0] == "id" and target[1] in self.vars: return self.vars[target[1]]
        if target[0] == "mem": return self.snap(target[1])
        return None
    def binop(self, op, a, b):
        if isinstance(a, tuple) or isinstance(b, tuple): return 0
        isf = isinstance(a, S) or isinstance(b, S)
        if op in ("<", ">", "<=", ">=", "==", "!="):
            x, y = val(a), val(b)
            return int({"<": x < y, ">": x > y, "<=": x <= y, ">=": x >= y, "==": x == y, "!=": x != y}[op])
        if isf:
            return {"+": lambda: S._n(a) + b, "-": lambda: S._n(a) - b, "*": lambda: S._n(a) * b, "/": lambda: S._n(a) / b}[op]()
        a, b = int(a), int(b)
        return {"+": a + b, "-": a - b, "*": a * b, "/": a // b if b else 0, "%": a % b if b else 0, "&": a & b, "|": a | b, "^": a ^ b, "<<": a << b, ">>": a >> b}[op]
    def load(self, addr):
        if isinstance(addr, tuple) and addr[0] == "ref": return addr[2]
        a = int(val(addr)) if not isinstance(addr, tuple) else None
        return self.mem.get(a, S(0.0, f"?{a}"))
    def assign(self, lhs, v):
        if lhs[0] == "id": self.vars[lhs[1]] = v; return v
        if lhs[0] == "un" and lhs[1] == "*":
            a = self.ev(lhs[2])
            if isinstance(a, tuple) and a[0] == "ref": self.assign(a[1], v)
            else: self.mem[int(val(a))] = v
            return v
        if lhs[0] == "mem" or lhs[0] == "idx":
            base = lhs[1]
            while base[0] in ("mem", "idx"): base = base[1]
            if base[0] == "id": self.vars[base[1]] = v if not isinstance(v, int) or lhs[0] == "mem" and False else v
            return v
        return v
    def call(self, e):
        f = e[1][1] if e[1][0] == "id" else None
        args = [self.ev(a) for a in e[2]] if f != "Network::cNetworkJunctionBuilder::addRailPiece" else None
        if f in ("_mm_xor_ps",):
            p = self.ev(e[2][0]); return p.negated() if isinstance(p, Plane) else p
        if f in ("fmaxf",): a, b = [self.ev(x) for x in e[2]]; return S(max(val(a), val(b)), f"max({a}, {b})")
        if f in ("fminf",): a, b = [self.ev(x) for x in e[2]]; return S(min(val(a), val(b)), f"min({a}, {b})")
        if f in ("sqrtf", "fsqrt"): a = self.ev(e[2][0]); return S(math.sqrt(max(val(a), 0)), f"sqrt({a})")
        if f in ("fabs", "fabsf"): a = self.ev(e[2][0]); return S(abs(val(a)), f"|{a}|")
        if f in ("sub_180A37A10", "Network::cNetworkJunctionBuilder::findProfileCrossingWithPlanes"):
            return self.crossing(e[2])
        if f == "Network::cNetworkJunctionBuilder::addRailPiece":
            return self.piece(e[2])
        if f == "sub_180A5AAA0": return S(20.0, "len")
        self.log.append(f)
        return 0
    def crossing(self, args):
        prof1, o1, prof2, o2, out, flag, endB = args[:7]
        self.cid += 1
        c = self.cid
        a = [self.ev(x) for x in args]
        self.setref(args[4], Plane("wall" if int(val(a[5])) == 0 else "sq", c))
        self.setref(args[6], Plane("sq", c))
        self.xings = getattr(self, "xings", {}); self.xings[c] = (self.name_of(args[0]), a[1], self.name_of(args[2]), a[3], int(val(a[5])))
        print(f"  X{c}: {self.name_of(args[0])}@{a[1]}  x  {self.name_of(args[2])}@{a[3]}  flag={int(val(a[5]))}")
        return 1
    def name_of(self, e):
        if e[0] == "un" and e[1] == "&": return self.name_of(e[2])
        if e[0] == "mem": return self.name_of(e[1])
        return e[1] if e[0] == "id" else str(e)
    def setref(self, argexpr, v):
        if argexpr[0] == "un" and argexpr[1] == "&": self.assign(argexpr[2], v)
    def piece(self, args):
        a = [self.ev(x) for x in args]
        rules, prof, d0, d1, lat0, dlat, p7, p8, hf, ea, f11, eb, n, piece, p15, a16, a17, a18, a19, last = a
        def pl(x):
            if isinstance(x, tuple) and x[0] == "ref": return x[2]
            return x
        row = dict(prof=self.name_of(args[1]), d0=d0, d1=d1, lat0=lat0, dlat=dlat, en=int(val(hf)), start=pl(ea), f11=int(val(f11)), end=pl(eb), piece=self.name_of(args[13]) , last=int(val(last)))
        self.rows.append(row)
        n_ = len(self.rows)
        row['xs'] = dict(self.xings)
        print(f"{n_:3d} {row['prof']:7s} d[{d0} .. {d1}] lat {lat0} +{dlat}  start={'%s' % row['start'] if row['en'] else '-'}  piece={row['piece']}" + (f" END={row['end']}" if row['f11'] else "") + (" LAST" if row['last'] else ""))
        return 0

GLOB = {}

def run(path, name, params, mem):
    src = open(path).read()
    src = re.sub(r"//[^\n]*", "", src)
    i = src.index("{")
    body = src[i:]
    toks = lex(body)
    ast = P(toks).block()
    it = Interp("", params, mem)
    def exe(n):
        k = n[0]
        if k == "block":
            for s in n[1]: exe(s)
        elif k == "expr": it.ev(n[1])
        elif k == "if":
            if has_break(n): return
            if val(it.ev(n[1])): exe(n[2])
            elif n[3]: exe(n[3])
        elif k == "return": raise Ret()
    def has_break(n):
        return "__debugbreak" in repr(n)
    try: exe(ast)
    except (Ret, ValueError): pass
    return it

if __name__ == "__main__":
    pass
