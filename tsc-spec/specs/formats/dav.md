# Audio (`.dav`)

Status: draft
Evidence: headers of all 1,555 loose files. Made by the shipped `ConvertToDav`.

## Format
A RIFF WAVE file with **every byte XORed with 0x7B**. Undo the XOR and the result is
an ordinary `.wav`. No extra header; the size is unchanged.

## Contents seen
- PCM only (format tag 1), 16-bit except three 8-bit files.
- Mostly mono, which 3D positioning needs; about 10 % stereo.
- Rates mostly 32000, 44100, 22050 and 11025 Hz, with odd ones (40064, 29376, …).
  Any rate must be accepted.

## Edge cases
- In 28 % of files the RIFF size field does not equal file size − 8. Trust the chunk
  sizes and the real file size.
- Other chunks (`fact`, `LIST`, `cue `, `PAD `) occur. Skip unknown ones.
- One file (`Refuelling.dav`) has only its first bytes altered differently and does
  not decode; treat as unplayable.

Plain `.wav` also exists (2 files). The shipped docs say scripts may name either.

## Open questions
- Where loop points come from (`cue ` chunk, or [.proxy](proxy.md) settings only)?

## Loop points
The first loop of the `smpl` chunk (start and end, at offsets 44 and 48 of the chunk) splits the
sample into intro, body and outro (sound.md, "Playback of a sample"). The loader (IDA
`kLoud::cSampleWav` 0x1807b7af0) also reads `cue ` and `LIST/adtl`; a "start" label sets a field
whose use was not found (sound.md: the value is the cue's byte offset, kept at +0x60 of the sample and exposed in seconds; no consumer found, probably unused).
