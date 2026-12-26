"""Checks the symbolic runs against runs with random numbers for every crossing and length, in which no
condition is open: the pieces laid must be the same."""
import random, sys
import cint2, gen, runslip
from cint2 import F

def number(e, env):
    t = e[0]
    if t == "k": return e[1]
    if t == "v": return 0.0 if e[1].startswith(("UNSET", "STALE")) else env[e[1]]
    if t == "found": return env["found%d" % e[1]]
    if t == "turn":
        line, c, kind = e[1]
        return env["turn"](line, c, kind, round(number(e[2], env), 4))
    if t == "sel": return number(e[2] if number(e[1], env) else e[3], env)
    x = [number(y, env) for y in e[1:]]
    return {"add": lambda: x[0] + x[1], "sub": lambda: x[0] - x[1], "mul": lambda: x[0] * x[1],
            "div": lambda: x[0] / x[1] if x[1] else 0.0, "neg": lambda: -x[0], "max": lambda: max(x), "min": lambda: min(x),
            "abs": lambda: abs(x[0]), "sqrt": lambda: max(x[0], 0) ** .5, "lt": lambda: x[0] < x[1], "le": lambda: x[0] <= x[1],
            "gt": lambda: x[0] > x[1], "ge": lambda: x[0] >= x[1], "eq": lambda: x[0] == x[1], "ne": lambda: x[0] != x[1],
            "not": lambda: not x[0], "and": lambda: bool(x[0] and x[1]), "or": lambda: bool(x[0] or x[1])}[t]()

def key(it, c): return it.key(c)

def laid(rows, num, start):
    out = []
    for r in rows:
        if not all(num(g) for g in r["guard"]): continue
        en = r["en"]
        en = num(en) if isinstance(en, tuple) else en
        out.append((r["prof"],) + tuple(round(num(r[k].e), 5) for k in ("d0", "d1", "lat0", "dlat"))
                   + (start(r) if en else None,) + (tuple(sorted((s, round(num(a.e), 5)) for s, a in r.get("angles", {}).items())),))
    return out

def main(jobs, first, times):
    for name, fn, n, glob, file in jobs:
        sym = runslip.go(fn, n, glob)
        seen = set()
        for seed in range(first, first + times):
            rnd = random.Random(seed)
            table = {}
            far = rnd.choice([4.0, 12.0, 30.0])
            miss = rnd.choice([0.0, 0.1, 0.4])
            def fixed(k):
                if k not in table: table[k] = (rnd.random() >= miss, round(rnd.uniform(0, far), 3), round(rnd.uniform(0, far), 3))
                return table[k]
            values = dict(runslip.nominal)
            env = {v[0]: v[1] for v in values.values()}
            for k, (sname, v) in list(values.items()):
                if sname.startswith("B"):
                    env[sname] = round(rnd.uniform(0, far), 3)
            for k, (sname, v) in list(values.items()): values[k] = (sname, env[sname])
            g = {k: F.c(env[v.e[1]]) for k, v in (glob or {}).items()}
            real = runslip.go(fn, n, g, fixed, values, concrete=True)
            for c in sym.xings:
                there, a, b = fixed(key(sym, c))
                env["found%d" % c], env["X%da" % c], env["X%db" % c] = there, a * there, b * there
            env["turn"] = lambda line, c, kind, at: fixed(("turn", line, key(sym, c), kind, at))[1] / 40
            for p in ("profile", "a2", "a3", "a4p"): env["len_" + p] = fixed(("len", p))[1]
            plane = lambda it: lambda r: (key(it, r["start"].cid), r["start"].kind, r["start"].neg) if getattr(r["start"], "kind", "zero") != "zero" else None
            want = laid(real.rows, lambda e: number(e, env), plane(real))
            have = laid(sym.rows, lambda e: number(e, env), plane(sym))
            if sorted(want, key=repr) != sorted(have, key=repr):
                print(name, "seed", seed, "DIFFERS")
                near = lambda rows, num, x: [(r["fn"].split("::")[-1], i, "en", r["en"] if not isinstance(r["en"], tuple) else (cint2.show(r["en"])[:150], num(r["en"])), r["start"]) for i, r in enumerate(rows, 1) if round(num(r["d0"].e), 5) == x[1] and round(num(r["d1"].e), 5) == x[2] and all(num(g) for g in r["guard"])]
                for x in want:
                    if x not in have: print("   ", near(real.rows, lambda e: number(e, env), x))
                for x in have:
                    if x not in want: print("   ", near(sym.rows, lambda e: number(e, env), x))
                for x in want:
                    if x not in have: print("  original only", x)
                for x in have:
                    if x not in want: print("  table only", x)
                return 1
            seen.update(i for i, r in enumerate(sym.rows) if all(number(g, env) for g in r["guard"]))
        print("%s: %d random junctions agree; never laid: %s" % (name, times, [i + 1 for i in range(len(sym.rows)) if i not in seen]))
    return 0

if __name__ == "__main__":
    # verify.py [TIMES [FIRST_SEED [JOB]]]
    a = [int(x) for x in sys.argv[1:]] + [None] * 3
    sys.exit(main(gen.JOBS if a[2] is None else [gen.JOBS[a[2]]], a[1] or 0, a[0] or 100))
