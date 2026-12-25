"""Writes the junction piece tables of the engine: `python3 gen.py OUT_DIR` (OUT_DIR = crates/world/src/junction)."""
import sys, os
import emit, runslip
from cint2 import Vn

out = sys.argv[1]

def garbage(r):
    """Pieces that read state the builder never set here (a stale global from another junction): a stretch
    that ends at zero, or starts before the line does."""
    d0, d1 = r["d0"].e, r["d1"].e
    return d1 == ("k", 0.0) or (d0[0] == "k" and d0[1] < 0)

JOBS = [
    ("three-way", "Network::cNetworkJunctionBuilder::build3WayRails", 3, None, None, "threeway.rows"),
    ("double slip", "sub_180A4F0A0", 4, None, None, "doubleslip.rows"),
    ("single slip", "sub_180A4C410", 3,
     {"flt_1817B3190": Vn("B9", 3.0, True), "flt_1817B319C": Vn("B12", 3.0, True)}, garbage, "singleslip.rows"),
]
for name, fn, n, glob, drop, file in JOBS:
    it = runslip.go(fn, n, glob)
    open(os.path.join(out, file), "w").write(emit.text(it, name, drop))
