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
branches, jumps included, and joins them again where they meet. `loader.py` fetches the decompiled helpers from IDA into
a local `raw/` folder (git-ignored, never committed; delete it after renaming functions) through `ida.py` (MCP client).

- `python3 gen.py OUT_DIR` runs the three-way, double slip and single slip builders and writes `threeway.rows`,
  `doubleslip.rows` and `singleslip.rows`, read by `tsc-engine/crates/world/src/junction/rowtext.rs` (the format is
  described there). `runslip.py` sets up one builder, `emit.py` writes the table.
- `python3 verify.py [TIMES [FIRST_SEED [JOB]]]` checks the tables: it runs the builders again with random numbers for every
  crossing and length, where no condition is open, and compares the pieces. Run it after every change here. It cannot
  see what both runs get wrong, such as a function in `loader.SKIP` that matters or a finder's argument that is not read, so
  also look at a real junction (`LAY=1 cargo run --example slips ROUTE double`): both halves of a slip should match.
- Values that nothing in the junction wrote are named `STALE_…` or `UNSET`; no table should contain one.
