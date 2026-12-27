# OnCameraLeave

Status: draft
Script types: engine (rail vehicle scripts)
Direction: called by game (callback)
Subsystem: cab controls (`cControlContainer`)

## Called by
`cControlContainer::SetLocation(2)` when the camera leaves the vehicle.

## Signature
`OnCameraLeave()`: no arguments, no return value read.

## Behaviour
Only called if the script defines it. Scripts clear `InCab` / `InPass` here (Class 156).

## Timing
When the cab or the passenger camera is left for any other; see [OnCameraEnter](OnCameraEnter.md).

## Evidence
IDA `cCabCameraUpdate` end 0x180982F70, `cControlContainer::SetLocation` 0x180BAA680. Class 156 script `c156-dms-main.lua`.
