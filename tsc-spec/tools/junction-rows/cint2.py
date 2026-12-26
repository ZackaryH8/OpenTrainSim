#!/usr/bin/env python3
"""Symbolic runner for the junction rail builders (second version).

Floats are expression trees. Values that depend on the geometry of the lines (distances to crossings,
profile lengths) are 'dynamic'; a condition on one of those is run both ways and merged into a select.
Helper functions are run too, with the shared state they leave in globals. Prints rows; `rows` gives
them as data. Nothing from the decompiler is kept.
"""
import re, math
import cint
from cint import P, lex, Plane

BIG = 1e7
GLOBAL = re.compile(r"(flt|dword|byte|qword|xmmword|word|unk|off|stru|asc)_[0-9A-Fa-f]+$")


def K(x): return ("k", float(x))
def isk(e): return e[0] == "k"


def mk(op, *a):
    if op == "add":
        x, y = a
        if isk(x) and isk(y): return K(x[1] + y[1])
        if isk(x) and x[1] == 0: return y
        if isk(y) and y[1] == 0: return x
    elif op == "sub":
        x, y = a
        if isk(x) and isk(y): return K(x[1] - y[1])
        if isk(y) and y[1] == 0: return x
        if x == y: return K(0)
    elif op == "mul":
        x, y = a
        if isk(x) and isk(y): return K(x[1] * y[1])
        if (isk(x) and x[1] == 0) or (isk(y) and y[1] == 0): return K(0)
        if isk(x) and x[1] == 1: return y
        if isk(y) and y[1] == 1: return x
    elif op == "div":
        x, y = a
        if isk(x) and isk(y) and y[1] != 0: return K(x[1] / y[1])
    elif op == "neg":
        (x,) = a
        if isk(x): return K(-x[1])
        if x[0] == "neg": return x[1]
    elif op in ("max", "min"):
        x, y = a
        if isk(x) and isk(y): return K(max(x[1], y[1]) if op == "max" else min(x[1], y[1]))
        if x == y: return x
        if op == "min":
            if isk(y) and y[1] >= BIG: return x
            if isk(x) and x[1] >= BIG: return y
    return (op,) + a


def show(e):
    t = e[0]
    if t == "k": return repr(round(e[1], 6))
    if t == "v": return e[1]
    if t in ("add", "sub", "mul", "div"):
        return "(%s %s %s)" % (show(e[1]), {"add": "+", "sub": "-", "mul": "*", "div": "/"}[t], show(e[2]))
    if t == "neg": return "-" + show(e[1])
    if t in ("max", "min", "sqrt", "abs"): return "%s(%s)" % (t, ", ".join(show(x) for x in e[1:]))
    if t == "sel": return "sel(%s ? %s : %s)" % (show(e[1]), show(e[2]), show(e[3]))
    if t in ("lt", "le", "gt", "ge", "eq", "ne"): return "(%s %s %s)" % (show(e[1]), t, show(e[2]))
    if t == "found": return "found%d" % e[1]
    if t in ("and", "or"): return "(%s %s %s)" % (show(e[1]), t, show(e[2]))
    if t == "not": return "!" + show(e[1])
    return str(e)


def dyn_of(e):
    if e[0] == "v": return e[2] if len(e) > 2 else False
    if e[0] == "k": return False
    if e[0] in ("found", "turn"): return True
    return any(dyn_of(x) for x in e[1:] if isinstance(x, tuple))


class F:
    def __init__(self, val, e):
        self.val = float(val); self.e = e; self.dyn = dyn_of(e)
    def __repr__(self): return show(self.e)
    def __float__(self): return self.val
    def __bool__(self): return self.val != 0.0
    @staticmethod
    def c(x): return x if isinstance(x, F) else F(float(x), K(x))
    def __add__(a, b): b = F.c(b); return F(a.val + b.val, mk("add", a.e, b.e))
    __radd__ = lambda a, b: F.c(b) + a
    def __sub__(a, b): b = F.c(b); return F(a.val - b.val, mk("sub", a.e, b.e))
    __rsub__ = lambda a, b: F.c(b) - a
    def __mul__(a, b): b = F.c(b); return F(a.val * b.val, mk("mul", a.e, b.e))
    __rmul__ = lambda a, b: F.c(b) * a
    def __truediv__(a, b):
        b = F.c(b); return F(a.val / b.val if b.val else 0.0, mk("div", a.e, b.e))
    __rtruediv__ = lambda a, b: F.c(b) / a
    def __neg__(a): return F(-a.val, mk("neg", a.e))


def Vn(name, val, dyn=False): return F(val, ("v", name, dyn))


class Cond:
    """A comparison or a found flag that depends on geometry. val is the nominal outcome."""
    def __init__(self, val, e): self.val = int(val); self.e = e
    def __bool__(self): return bool(self.val)
    def __repr__(self): return show(self.e)


def val(x):
    if isinstance(x, (F, Cond)): return x.val
    return x


def esym(x):
    if isinstance(x, (F, Cond)): return x.e
    return K(x)


def flag(x):
    """A value as a condition, if it depends on geometry."""
    if isinstance(x, F) and x.dyn: return Cond(x.val != 0, truth(x.e))
    return x


def truth(e):
    """An expression as a condition: selects between 0 and 1 are the condition itself."""
    if e[0] != "sel": return e
    c, a, b = e[1], truth(e[2]), truth(e[3])
    no, yes = K(0), K(1)
    if a == b: return a
    if (a, b) == (yes, no): return c
    if (a, b) == (no, yes): return neg(c)
    if b == no: return a if a == c else ("and", c, a)
    if a == no: return ("and", neg(c), b)
    if a == yes: return ("or", c, b)
    if b == yes: return ("or", neg(c), a)
    return ("sel", c, a, b)


def is_flag(x): return isinstance(x, Cond) or (isinstance(x, int) and x in (0, 1))


class Either:
    """One of two planes, by a condition."""
    def __init__(self, cond, a, b): self.cond, self.a, self.b = cond, a, b
    def negated(self): return Either(self.cond, self.a.negated(), self.b.negated())
    def options(self, guard=()):
        for c, x in ((self.cond, self.a), (neg(self.cond), self.b)):
            if isinstance(x, Either): yield from x.options((*guard, c))
            else: yield [*guard, c], x


NONE = Plane("zero")


def same_plane(a, b):
    if isinstance(a, Either) or isinstance(b, Either):
        return type(a) is type(b) and a.cond == b.cond and same_plane(a.a, b.a) and same_plane(a.b, b.b)
    return (a.kind, a.cid, a.neg) == (b.kind, b.cid, b.neg)


class Ref:
    def __init__(self, target, frame): self.target, self.frame = target, frame


class Refs:
    """One of two references, by a condition."""
    def __init__(self, cond, a, b): self.cond, self.a, self.b = cond, a, b


class Run:
    hooks = {}

    def __init__(self, mem, loader=None, globals_reader=None):
        self.vars = {}; self.mem = mem; self.rows = []; self.guard = []
        self.xings = {}; self.nx = 0; self.log = []
        self.glob = {}; self.loader = loader; self.greader = globals_reader; self.depth = 0
        self.fcache = {}; self.trace = False; self.scales = {}; self.fstack = []
        self.nominal = {}; self.live = True; self.pending = {}; self.passed = set(); self.body = None
        self.lost = set()
        self.nest = 0; self.entry = []; self.fixed = None

    # ------------------------------------------------------------ eval
    def getvar(self, n):
        if n in self.vars: return self.vars[n]
        if GLOBAL.match(n):
            if n in self.glob: return self.glob[n]
            v = self.greader(n) if self.greader else F.c(0)
            if self.fixed and dyn_of(esym(v) if isinstance(v, (F, Cond)) else K(0)): v = F.c(0) if isinstance(v, F) else 0
            self.glob[n] = v
            return v
        return 0

    def ev(self, e):
        k = e[0]
        if k == "int": return e[1]
        if k == "flt": return F.c(e[1])
        if k == "id": return self.getvar(e[1])
        if k == "cast": return self.ev(e[2])
        if k == "tern":
            c = flag(self.ev(e[1]))
            if isinstance(c, Cond):
                return self.merge1(c, self.ev(e[2]), self.ev(e[3]))
            return self.ev(e[2]) if val(c) else self.ev(e[3])
        if k == "assign": return self.assign(e[1], self.ev(e[2]))
        if k == "un":
            op = e[1]
            if op == "-":
                v = self.ev(e[2]); return -v
            if op == "+": return self.ev(e[2])
            if op == "!":
                v = flag(self.ev(e[2]))
                if isinstance(v, Cond): return Cond(not v.val, neg(v.e))
                return 0 if val(v) else 1
            if op == "~": return ~int(val(self.ev(e[2])))
            if op == "&": return Ref(e[2], self.vars)
            if op == "*": return self.load(self.ev(e[2]))
        if k == "bin":
            op = e[1]
            if op in ("&&", "||"):
                a = flag(self.ev(e[2]))
                stops = 0 if op == "&&" else 1
                if not isinstance(a, Cond) and bool(val(a)) == bool(stops): return stops
                b = flag(self.ev(e[3]))
                if not isinstance(b, Cond) and bool(val(b)) == bool(stops): return stops
                if not isinstance(a, Cond) and isinstance(b, Cond): return b
                if not isinstance(b, Cond) and isinstance(a, Cond): return a
                if isinstance(a, Cond) or isinstance(b, Cond):
                    r = (val(a) and val(b)) if op == "&&" else (val(a) or val(b))
                    return Cond(r, ("and" if op == "&&" else "or", esym(a), esym(b)))
                return 1 if ((val(a) and val(b)) if op == "&&" else (val(a) or val(b))) else 0
            if op in ("+", "-") and e[2][0] == "id" and self.scales.get(e[2][1], 1) != 1:
                r = self.ev(e[3])
                if not isinstance(r, (F, Cond, Ref, str, tuple, Plane)):
                    r = int(r) * self.scales[e[2][1]]
                    return self.binop(op, self.ev(e[2]), r)
            return self.binop(op, self.ev(e[2]), self.ev(e[3]))
        if k == "comma":
            r = 0
            for x in e[1]: r = self.ev(x)
            return r
        if k == "mem": return self.ev(e[1])
        if k == "idx":
            a = self.ev(e[1]); i = self.ev(e[2])
            if e[1][0] == "id" and isinstance(a, int) and isinstance(i, int):
                return self.load(a + i * self.scales.get(e[1][1], 1))
            return a
        if k == "call": return self.call(e)
        if k == "post": return 0
        raise ValueError(e)

    def merge1(self, c, a, b):
        if isinstance(a, F) and isinstance(b, F):
            if a.e == b.e: return a
            return F(a.val if c.val else b.val, ("sel", c.e, a.e, b.e))
        if isinstance(a, (int, float)) and isinstance(b, (int, float)) and a == b: return a
        if is_flag(a) and is_flag(b):
            return Cond(a.val if c.val and isinstance(a, Cond) else b.val if not c.val and isinstance(b, Cond)
                        else (a if c.val else b), truth(("sel", c.e, esym(a), esym(b))))
        if isinstance(a, (int, float, F)) and isinstance(b, (int, float, F)):
            a, b = F.c(a), F.c(b)
            return F(a.val if c.val else b.val, ("sel", c.e, a.e, b.e))
        if isinstance(a, (Plane, Either)) or isinstance(b, (Plane, Either)):
            a, b = [x if isinstance(x, (Plane, Either)) else NONE for x in (a, b)]
            return a if same_plane(a, b) else Either(c.e, a, b)
        if isinstance(a, (Ref, Refs)) and isinstance(b, (Ref, Refs)):
            if isinstance(a, Ref) and isinstance(b, Ref) and a.target == b.target and a.frame is b.frame: return a
            return Refs(c, a, b)
        # An address on one path and nothing on the other: only the path that has it uses it.
        for x, y in ((a, b), (b, a)):
            if isinstance(x, (Ref, Refs)) and isinstance(y, (int, F)) and val(y) == 0: return x
        if type(a) is not type(b) or a != b: self.lost.add((self.fstack[-1] if self.fstack else "", type(a).__name__, type(b).__name__, str(a)[:40], str(b)[:40]))
        return a if c.val else b

    def binop(self, op, a, b):
        if isinstance(a, (tuple, str, Ref, Refs, Plane, Either)) or isinstance(b, (tuple, str, Ref, Refs, Plane, Either)): return 0
        isf = isinstance(a, F) or isinstance(b, F)
        if op in ("<", ">", "<=", ">=", "==", "!="):
            name = {"<": "lt", ">": "gt", "<=": "le", ">=": "ge", "==": "eq", "!=": "ne"}[op]
            x, y = val(a), val(b)
            r = {"lt": x < y, "gt": x > y, "le": x <= y, "ge": x >= y, "eq": x == y, "ne": x != y}[name]
            if (isinstance(a, F) and a.dyn) or (isinstance(b, F) and b.dyn) or isinstance(a, Cond) or isinstance(b, Cond):
                return Cond(r, (name, esym(a), esym(b)))
            return int(r)
        if isf and op in ("&", "|", "^", "<<", ">>", "%"):
            a, b = int(val(a)), int(val(b)); isf = False
        if isf:
            a, b = F.c(a), F.c(b)
            return {"+": lambda: a + b, "-": lambda: a - b, "*": lambda: a * b, "/": lambda: a / b}[op]()
        if isinstance(a, Cond): a = a.val
        if isinstance(b, Cond): b = b.val
        a, b = int(a), int(b)
        return {"+": a + b, "-": a - b, "*": a * b, "/": a // b if b else 0, "%": a % b if b else 0,
                "&": a & b, "|": a | b, "^": a ^ b, "<<": a << b, ">>": a >> b}[op]

    def load(self, addr):
        if isinstance(addr, Refs): return self.merge1(addr.cond, self.load(addr.a), self.load(addr.b))
        if isinstance(addr, Ref): return self.in_frame(addr, lambda: self.ev(addr.target))
        if isinstance(addr, (Plane, Either, str, tuple)): return addr
        try: a = int(val(addr))
        except (ValueError, TypeError): return F.c(0)
        if isinstance(addr, int) and addr == 0: return F.c(0)
        if a in self.mem: return self.mem[a]
        return F.c(0)

    def in_frame(self, ref, fn):
        saved = self.vars; self.vars = ref.frame
        try: return fn()
        finally: self.vars = saved

    def assign(self, lhs, v):
        if lhs[0] == "id":
            if GLOBAL.match(lhs[1]): self.glob[lhs[1]] = v
            else: self.vars[lhs[1]] = v
            return v
        if lhs[0] == "cast": return self.assign(lhs[2], v)
        if lhs[0] == "call" and lhs[1][0] == "id" and lhs[1][1] in ("LOBYTE", "LODWORD", "HIDWORD", "BYTE1", "LOWORD", "SLOBYTE"):
            tgt = lhs[2][0]
            if tgt[0] == "id" and isinstance(self.getvar(tgt[1]), (Plane, Either)) and lhs[1][1] != "LOBYTE": return v
            return self.assign(tgt, v)
        if lhs[0] == "un" and lhs[1] == "*":
            t = lhs[2]
            while t[0] == "cast": t = t[2]
            if t[0] == "id" and t[1] in self.scales.get("arrays", ()): return self.assign(t, v)
            a = self.ev(lhs[2])
            if isinstance(a, Ref): self.in_frame(a, lambda: self.assign(a.target, v))
            elif lhs[2][0] == "id" and (isinstance(a, (Plane, Either, str, F)) or (isinstance(a, int) and a == 0)):
                self.assign(lhs[2], v)
            else:
                try: self.mem[int(val(a))] = v
                except (ValueError, TypeError): pass
            return v
        if lhs[0] in ("mem", "idx"):
            base = lhs[1]
            nonzero = lhs[0] == "mem" or (lhs[0] == "idx" and not (lhs[2][0] == "int" and lhs[2][1] == 0))
            while base[0] in ("mem", "idx"): base = base[1]
            if base[0] == "id" and not (nonzero and isinstance(self.getvar(base[1]), (Plane, Either, str))): self.assign(base, v)
            return v
        return v

    def setref(self, argexpr, v):
        r = self.ev(argexpr)
        if isinstance(r, Ref): self.in_frame(r, lambda: self.assign(r.target, v))
        elif argexpr[0] == "id": self.assign(argexpr, v)

    def pname(self, e):
        v = None
        if e[0] == "un" and e[1] == "&": return self.pname(e[2])
        if e[0] == "id":
            v = self.getvar(e[1])
            return v if isinstance(v, str) else e[1]
        return str(e)

    # ------------------------------------------------------------ calls
    def call(self, e):
        f = e[1][1] if e[1][0] == "id" else None
        args = e[2]
        if f in ("fmaxf", "fminf"):
            a, b = [F.c(self.ev(x)) for x in args]
            op = "max" if f == "fmaxf" else "min"
            return F(max(a.val, b.val) if op == "max" else min(a.val, b.val), mk(op, a.e, b.e))
        if f in ("sqrtf", "fsqrt"):
            a = F.c(self.ev(args[0])); return F(math.sqrt(max(a.val, 0)), mk("sqrt", a.e))
        if f in ("fabs", "fabsf"):
            a = F.c(self.ev(args[0])); return F(abs(a.val), mk("abs", a.e))
        if f in ("LOBYTE", "SLOBYTE", "LODWORD", "BYTE1", "LOWORD", "SLODWORD", "COERCE_FLOAT", "COERCE_UNSIGNED_INT", "_mm_cvtss_f32"):
            return self.ev(args[0])
        if f == "_mm_xor_ps":
            p = self.ev(args[0]); return p.negated() if isinstance(p, (Plane, Either)) else p
        if f == "Network::cNetworkJunctionBuilder::findProfileCrossingWithPlanes": return self.withplanes(args)
        if f == "Network::cNetworkJunctionBuilder::findProfileCrossing": return self.find(args)
        if f == "Network::cNetworkJunctionBuilder::addRailPiece": return self.piece(args)
        if f == "Network::cNetworkJunctionBuilder::profileLength":
            n = self.pname(args[0])
            if self.fixed: return F.c(self.fixed(("len", n))[1])
            return Vn("len_" + n, 20.0, True)
        if f == "Network::cNetworkJunctionBuilder::isClearOfWall":
            # Whether a rail has gone 1.5 widths from a wall (both sides of it together) between two
            # distances, going by its direction at the second: sin(angle) of line and wall is `turn`.
            line = self.pname(args[0]); near, far = F.c(self.ev(args[1])), F.c(self.ev(args[2]))
            sin = self.turn(line, self.load(self.ev(args[3])), far)
            return self.binop(">", (sin * (far - near)) * 2.0, F.c(self.ev(args[4])) * 1.5)
        if f == "setBladeStateAngle":
            # The angle the blade laid last has in one state of the pattern.
            state = int(val(self.ev(args[2]))); angle = F.c(self.ev(args[3]))
            self.rows[-1].setdefault("angles", {})[state] = angle
            return 0
        if f == "Network::cNetworkJunctionBuilder::getProfilePointAtOffset" and self.rows:
            # The place the blade laid last turns about.
            self.rows[-1].setdefault("pivot", F.c(self.ev(args[1])))
        if f in self.hooks: return self.hooks[f](self, args)
        if f and self.loader:
            fn = self.fcache.get(f)
            if fn is None:
                fn = self.fcache[f] = self.loader(f) or False
            if fn: return self.invoke(f, fn, args)
        self.log.append(f)
        return 0

    def invoke(self, f, fn, argexprs):
        params, ast, scales = fn
        vals = [self.ev(a) for a in argexprs]
        if self.depth > 30: self.log.append("depth " + f); return 0
        saved = self.vars; self.vars = {}
        saved_scales = self.scales; self.scales = scales
        for p, v in zip(params, vals): self.vars[p] = v
        self.depth += 1; self.fstack.append(f)
        if self.trace: print("  " * self.depth + "-> " + f)
        self.function(ast)
        rv = self.vars.get("__ret", 0)
        self.depth -= 1; self.fstack.pop()
        self.vars = saved; self.scales = saved_scales
        return rv

    def turn(self, line, plane, at):
        if isinstance(plane, Either):
            return self.merge1(Cond(1, plane.cond), self.turn(line, plane.a, at), self.turn(line, plane.b, at))
        if not isinstance(plane, Plane) or not plane: return F.c(0)
        if self.fixed: return F.c(self.fixed(("turn", line, self.key(plane.cid), plane.kind, round(at.val, 4)))[1] / 40)
        return F(0.2, ("turn", (line, plane.cid, plane.kind), at.e))

    def key(self, c):
        """What a crossing is of, whatever its number."""
        x = self.xings[c]
        return (x["a"], repr(x["oa"]), x["b"], repr(x["ob"]), x["back"])

    def withplanes(self, args):
        A, oa, B, ob, out, flag, endb, da, db, pt, fwd = args[:11]
        self.nx += 1; c = self.nx
        oa_, ob_ = self.ev(oa), self.ev(ob)
        fl = int(val(self.ev(flag)))
        self.xings[c] = dict(a=self.pname(A), oa=esym(oa_), b=self.pname(B), ob=esym(ob_), flag=fl,
                             back=not val(self.ev(fwd)))
        self.setref(out, Plane("wall" if fl == 0 else "sq", c))
        self.setref(endb, Plane("sq", c))
        if self.fixed: return self.known(c, da, db)
        self.found(c, da, db)
        return Cond(1, ("found", c))

    def found(self, c, da, db):
        """The finder leaves its results as they were when the lines do not cross."""
        there = Cond(1, ("found", c))
        for arg, side in ((da, "a"), (db, "b")):
            new = Vn("X%d%s" % (c, side), 3.0, True)
            r = self.ev(arg)
            if not isinstance(r, Ref): self.setref(arg, new); continue
            t = r.target
            held = not (t[0] == "id" and t[1] not in r.frame and not GLOBAL.match(t[1]))
            old = F.c(self.load(r)) if held else Vn("UNSET", 0.0, True)
            # What nothing in this junction wrote is whatever memory held; it is taken as 0, which is
            # also what a crossing's distance reads as in the tables when there is no crossing.
            nothing = old.e == K(0) or (old.e[0] == "v" and old.e[1].startswith(("UNSET", "STALE")))
            self.setref(arg, new if nothing else self.merge1(there, new, old))

    def known(self, c, da, db):
        """A crossing in a run with numbers for everything (see verify.py)."""
        there, a, b = self.fixed(self.key(c))
        if there: self.setref(da, F.c(a)); self.setref(db, F.c(b))
        return int(there)

    def find(self, args):
        A, oa, B, ob, da, db, pt = args[:7]
        self.nx += 1; c = self.nx
        oa_, ob_ = self.ev(oa), self.ev(ob)
        self.xings[c] = dict(a=self.pname(A), oa=esym(oa_), b=self.pname(B), ob=esym(ob_), flag=None, back=False)
        if self.fixed: return self.known(c, da, db)
        self.found(c, da, db)
        return Cond(1, ("found", c))

    def piece(self, args):
        a = [self.ev(x) for x in args]
        rules, prof, d0, d1, lat0, dlat, p7, p8, hf, ea, f11, eb, n, piece, p15, a16, a17, a18, a19, last = a
        def pl(x):
            if isinstance(x, (Ref, Refs)): return self.load(x)
            return x
        row = dict(prof=prof if isinstance(prof, str) else self.pname(args[1]), d0=F.c(d0), d1=F.c(d1), lat0=F.c(lat0), dlat=F.c(dlat),
                   en=(hf.e if isinstance(hf, Cond) else int(val(hf))), start=pl(ea), f11=int(val(f11)),
                   end=pl(eb), piece=self.pname(args[13]), last=int(val(last)), guard=list(self.guard),
                   n=int(val(n)), force=(int(val(a16)), int(val(a18))), depth=self.depth, fn=self.fstack[-1] if self.fstack else '')
        self.rows.append(row)
        return 0

    def split(self):
        """The rows, with one for each plane where a piece's plane depends on a condition."""
        out = []
        for r in self.rows:
            if not isinstance(r["start"], Either): out.append(r); continue
            if not r["en"]: out.append(dict(r, start=NONE)); continue
            for guard, plane in r["start"].options():
                out.append(dict(r, start=plane, guard=r["guard"] + guard))
        self.rows = out

    # ------------------------------------------------------------ statements
    # A path is live or dead. `goto` and `return` park the path's state (and the condition it runs
    # under) at a label and leave it dead; the label merges what is parked there with the path that
    # reaches it. Blocks are walked even when dead, because a label may be inside one.
    def state(self): return (list(self.guard), dict(self.vars), dict(self.glob))

    def setstate(self, s):
        self.guard[:] = s[0]
        self.vars.clear(); self.vars.update(s[1]); self.glob.clear(); self.glob.update(s[2])

    def snap(self): return self.state() if self.live else None

    def restore(self, s):
        self.live = s is not None
        if s is not None: self.setstate(s)

    def join(self, a, b):
        """The state after either of two paths (None: a dead one)."""
        if a is None: return b
        if b is None: return a
        n = 0
        while n < len(a[0]) and n < len(b[0]) and a[0][n] == b[0][n]: n += 1
        ra, rb = a[0][n:], b[0][n:]
        if not ra or not rb: raise ValueError("one path contains the other")
        ca, cb = conj(ra), conj(rb)
        rest = disj(ca, cb)
        guard = a[0][:n] + ([] if rest == K(1) else [rest])
        pick = Cond(nominal_of(ra, self), ca)
        merged = []
        for i in (1, 2):
            m = {}
            for key in set(a[i]) | set(b[i]):
                va, vb = a[i].get(key), b[i].get(key)
                if va is None and vb is None: continue
                if va is None: m[key] = vb
                elif vb is None: m[key] = va
                elif va is vb: m[key] = va
                else: m[key] = self.merge1(pick, va, vb)
            merged.append(m)
        return (guard, merged[0], merged[1])

    def park(self, label):
        self.pending.setdefault(label, []).append(self.state())
        self.live = False

    def settle(self):
        """Outside every branch, with nothing parked, all paths have met again."""
        if self.live and self.nest == 0 and not self.pending: self.guard[:] = self.entry

    def tail(self, label, n=None):
        """The statements from a label to the jump that ends them, for a jump back to it."""
        n = self.body if n is None else n
        if n[0] == "block":
            for i, s in enumerate(n[1]):
                if s == ("label", label):
                    for j in range(i + 1, len(n[1])):
                        if n[1][j][0] in ("goto", "return"): return n[1][i + 1:j + 1]
                    raise ValueError("%s: %s runs on" % (self.fstack[-1:], label))
        for x in n[1:]:
            for y in (x if isinstance(x, list) else [x]):
                if isinstance(y, tuple) and y and y[0] in ("block", "if"):
                    found = self.tail(label, y)
                    if found: return found
        return None

    def arrive(self, label):
        self.passed.add(label)
        for s in self.pending.pop(label, []):
            self.restore(self.join(self.snap(), s))
        self.settle()

    def function(self, ast):
        """Runs a function's body; returns are joined at its end."""
        outer = (self.pending, self.passed, self.body)
        self.pending, self.passed, self.body, self.live = {}, set(), ast, True
        entry = list(self.guard)
        outer += (self.nest, self.entry)
        self.nest, self.entry = 0, entry
        self.exe(ast)
        self.arrive("return")
        if self.pending: raise ValueError("%s jumps back to %s" % (self.fstack[-1:], list(self.pending)))
        self.pending, self.passed, self.body, self.nest, self.entry = outer
        # Every path through a function comes back.
        self.guard[:] = entry

    def exe(self, n):
        k = n[0]
        if k == "block":
            for s in n[1]: self.exe(s)
        elif k == "label": self.arrive(n[1])
        elif k == "if":
            if "__debugbreak" in repr(n): return
            c = flag(self.ev(n[1])) if self.live else None
            start = self.snap()
            if start is None: yes = no = None
            elif isinstance(c, Cond):
                self.nominal[repr(c.e)] = c.val; self.nominal[repr(neg(c.e))] = int(not c.val)
                yes = (start[0] + [c.e], start[1], start[2])
                no = (start[0] + [neg(c.e)], dict(start[1]), dict(start[2]))
            elif val(c): yes, no = start, None
            else: yes, no = None, start
            self.nest += 1
            self.restore(yes); self.exe(n[2]); after = self.snap()
            self.restore(no)
            if n[3]: self.exe(n[3])
            self.restore(self.join(after, self.snap()))
            self.nest -= 1
            self.settle()
        elif not self.live or k == "nop": return
        elif k == "expr": self.ev(n[1])
        elif k == "goto":
            if n[1] not in self.passed: self.park(n[1])
            else:
                for s in self.tail(n[1]): self.exe(s)
        elif k == "return":
            self.vars["__ret"] = self.ev(n[1]) if n[1] is not None else 0
            self.park("return")
        elif k in ("while", "for"):
            if k == "for" and n[1] is not None: self.ev(n[1])
            cond, body, step = (n[1], n[2], None) if k == "while" else (n[2], n[4], n[3])
            for _ in range(64):
                c = self.ev(cond) if cond is not None else 1
                if isinstance(c, Cond): self.log.append("dyn loop"); break
                if not val(c): break
                self.exe(body)
                if step is not None: self.ev(step)
        else: raise ValueError(k)


def neg(e): return e[1] if e[0] == "not" else ("not", e)


def conj(es):
    out = None
    for e in es: out = e if out is None else ("and", out, e)
    return K(1) if out is None else out


def terms(e): return terms(e[1]) + terms(e[2]) if e[0] == "and" else [e]


def disj(a, b):
    """a or b, for conditions that cannot both hold."""
    ta, tb = terms(a), terms(b)
    if len(ta) == 1 and neg(ta[0]) in tb: tb = [t for t in tb if t != neg(ta[0])]
    elif len(tb) == 1 and neg(tb[0]) in ta: ta = [t for t in ta if t != neg(tb[0])]
    if not ta or not tb: return K(1)
    return ("or", conj(ta), conj(tb))


def nominal_of(guards, run):
    return int(all(run.nominal.get(repr(g), 1) for g in guards))


class P2(P):
    """cint.P with loops and the comma operator."""
    def expr(self):
        e = self.assign()
        if self.peek()[1] != ",": return e
        parts = [e]
        while self.peek()[1] == ",":
            self.eat(); parts.append(self.assign())
        return ("comma", parts)

    def stmt(self):
        k, v = self.peek()
        if v == "while":
            self.eat(); self.eat("("); c = self.expr(); self.eat(")")
            return ("while", c, self.stmt())
        if v == "do":
            self.eat(); body = self.stmt(); self.eat("while"); self.eat("("); c = self.expr(); self.eat(")"); self.eat(";")
            return ("block", [body, ("while", c, body)])
        if v == "for":
            self.eat(); self.eat("(")
            init = None if self.peek()[1] == ";" else self.expr(); self.eat(";")
            cond = None if self.peek()[1] == ";" else self.expr(); self.eat(";")
            step = None if self.peek()[1] == ")" else self.expr(); self.eat(")")
            return ("for", init, cond, step, self.stmt())
        if v == "switch": raise SyntaxError("switch")
        return super().stmt()


def elem_size(ctype):
    """Size of what a pointer of this declared type points at (0: not a pointer)."""
    if "*" not in ctype: return 0
    if "(" in ctype: return 8
    stars = ctype.count("*")
    base = ctype.replace("*", "").replace("const", "").replace("unsigned", "").strip()
    if stars > 1: return 8
    if base in ("char", "_BYTE", "bool", "__int8"): return 1
    if base in ("__int64", "_QWORD", "_UNKNOWN", "double"): return 8
    if base in ("__m128", "__int128", "_OWORD"): return 16
    return 4


def parse(text):
    src = re.sub(r"//[^\n]*", "", text)
    cut = src.index("{")
    sig = src[:cut]
    inner = sig[sig.index("(") + 1: sig.rindex(")")]
    params = [re.findall(r"[A-Za-z_][A-Za-z_0-9]*", p)[-1] for p in inner.split(",") if p.strip()]
    scales = {}
    decls = [p for p in inner.split(",") if p.strip()]
    for d in re.findall(r"^\s*([A-Za-z_][^;=\n(]*?)\s*([A-Za-z_][A-Za-z_0-9]*)(?:\[\d+\])?;", text, re.M):
        decls.append(d[0] + " " + d[1])
    for d in decls:
        m = re.match(r"(.*?)([A-Za-z_][A-Za-z_0-9]*)\s*$", d.strip())
        if m:
            sz = elem_size(m.group(1))
            if sz: scales[m.group(2)] = sz
    scales["arrays"] = set(re.findall(r"^\s*[A-Za-z_][^;=\n(]*?\s*([A-Za-z_][A-Za-z_0-9]*)\[\d+\];", text, re.M))
    return params, P2(lex(src[cut:])).block(), scales
