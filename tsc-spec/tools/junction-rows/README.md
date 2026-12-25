# junction-rows

`cint.py` runs the C-like pseudocode of one of the game's junction rail builders (decompiled in IDA and saved
to a file; nothing from IDA is kept here) with symbolic block values, and prints every `addRailPiece` call and every
profile crossing as a row. `crossing.py` is the setup for `cNetworkJunctionBuilder::buildCrossingRails`: the
block is filled with symbols (`h`, `r1`, `g`, `e`, `o`, `K`, `k5`...). Output is the table in
`tsc-engine/crates/world/src/junction/crossing.rs`.

`python3 crossing.py` expects `raw_0x180A41FC0.c` in the current folder.

## Interpreter for the bigger builders (3-way, slips)

`cint2.py` is a symbolic interpreter: floats are expression trees, geometry-dependent values (crossing
distances `Xn a/b`, profile lengths, block values `B9`..) stay symbolic, and a condition on them runs both
branches. `loader.py` fetches the decompiled helpers from IDA into a local `raw/` folder (git-ignored, never
committed) through `ida.py` (MCP client). `runslip.py` runs one builder with nominal sizes
(`python3 runslip.py sub_180A4F0A0 4` for the double slip) and `gen.py OUT_DIR` runs the three-way, double
slip and single slip builders and writes the tables `threeway.rows`, `doubleslip.rows` and `singleslip.rows` read
by `tsc-engine/crates/world/src/junction/rowtext.rs`. `emit.py` is the table writer.
