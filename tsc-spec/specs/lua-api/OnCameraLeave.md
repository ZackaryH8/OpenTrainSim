# OnCameraLeave

Status: draft
Script types: engine (rail vehicle scripts)
Direction: called by game (callback)
Subsystem: cab controls (`cControlContainer`)

## Called by
`cControlContainer::onCameraEvent` (event 2) when the camera leaves the vehicle.

## Signature
`OnCameraLeave()`: no arguments, no return value read.

## Behaviour
Only called if the script defines it. Scripts clear `InCab` / `InPass` here (Class 156).

## Timing
On the camera change. Which cameras raise it is **unverified** (QUESTIONS Q57).

## Evidence
IDA `cControlContainer::onCameraEvent` 0x180baa680. Class 156 script `c156-dms-main.lua`.
