import sys, cint2, loader
from cint2 import F, Vn
A4 = 1000
def block(nominal, concrete=False):
    mem = {}
    for k in range(31):
        if k == 30: mem[A4 + 8 + 4 * k] = -1
        elif 15 <= k <= 22: mem[A4 + 8 + 4 * k] = F.c(1e8)
        elif k in nominal:
            n, v = nominal[k]; mem[A4 + 8 + 4 * k] = F.c(v) if concrete and n.startswith("B") else Vn(n, v, n.startswith("B"))
        else: mem[A4 + 8 + 4 * k] = F.c(0)
    return mem
nominal = {0: ("h", .7175), 1: ("r1", .6475), 2: ("g", 1.5), 3: ("e2", .125), 4: ("o2", .05), 5: ("g2", .75),
           6: ("B6", 3.0), 7: ("B7", 3.0), 8: ("B8", 3.0), 9: ("B9", 3.0), 10: ("B10", 3.0), 11: ("B11", 3.0), 12: ("B12", 3.0), 13: ("B13", 1.0), 14: ("B14", 1.0),
           29: ("w", 0.07)}
def go(addr, nprof, glob=None, fixed=None, values=None, concrete=False):
    it = cint2.Run(block(values or nominal, concrete), loader.loader, loader.globals_reader)
    it.fixed = fixed
    for k, v in (glob or {}).items(): it.glob[k] = v
    it.trace = "-t" in sys.argv
    fn = loader.loader(addr)
    params, ast, scales = fn; it.scales = scales
    profs = ["profile", "a2", "a3", "a4p"][:nprof]
    for p, v in zip(params, profs + [A4]): it.vars[p] = v
    it.function(ast)
    it.split()
    return it
if __name__ == "__main__":
    it = go(sys.argv[1], int(sys.argv[2]))
    print("unhandled:", sorted(set(map(str, it.log))))
    print(len(it.rows), "rows")
    for i, r in enumerate(it.rows, 1):
        print(i, r["fn"], r["prof"], "d0=", r["d0"], "d1=", r["d1"], "lat0=", r["lat0"], "dlat=", r["dlat"], "en=", r["en"], "start=", r["start"], r["guard"] or "")
