"""Writes the junction piece tables of the engine: `python3 gen.py OUT_DIR` (OUT_DIR = crates/world/src/junction)."""
import os, sys
import emit, runslip
from cint2 import Vn

B = "Network::cNetworkJunctionBuilder::"
JOBS = [
    ("three-way", B + "build3WayRails", 3, None, "threeway.rows"),
    ("double slip", B + "buildDoubleSlipRails", 4, None, "doubleslip.rows"),
    ("single slip", B + "buildSingleSlipRails", 3,
     {"flt_1817B3190": Vn("B9", 3.0, True), "flt_1817B319C": Vn("B12", 3.0, True)}, "singleslip.rows"),
]
if __name__ == "__main__":
    for name, fn, n, glob, file in JOBS:
        open(os.path.join(sys.argv[1], file), "w").write(emit.text(runslip.go(fn, n, glob), name))
