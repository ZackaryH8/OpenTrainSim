# Data curves (`.dcsv`)

Status: draft
Evidence: 175 loose files, all with the same root.

## Purpose
A one-input curve, such as tractive effort against speed, or a number strip mapping.

## Format
SERZ-style **XML** (see [../serz.md](../serz.md)), never binary. Root `cCSVArray` →
`CSVItem` → list of `cCSVItem`, each with `X` (f32), `Y` (f32), `Name` (string,
often empty).

For number files `Name` carries text used as a vehicle number; for curves X is the
input and Y the output. Units depend on the blueprint that refers to the file.

## Open questions
- Interpolation, and behaviour outside the first and last X.
- X is ascending in 169 of 175 files; what happens in the others? Is the text or `alt_encoding` used when they differ?
