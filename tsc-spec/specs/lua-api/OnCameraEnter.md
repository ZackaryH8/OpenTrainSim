# OnCameraEnter

Status: draft
Script types: engine (rail vehicle scripts)
Direction: called by game (callback)
Subsystem: cab controls (`cControlContainer`)

## Called by
`cControlContainer::onCameraEvent` (event 1) when the camera comes into the vehicle.

## Signature
`OnCameraEnter(cabEnd, passenger)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| cabEnd | number | The vehicle's cab end (`cControlContainer::getCabEnd`, +0x2C4 of the +0x28 base): 1 = A end; the B end is nonzero (2 inferred); 0 on a vehicle the player is not in. Set by `cConsist::MovedToCab`, which gives the vehicle moved into its end and every other vehicle of the consist 0. |
| passenger | number | 1 if the camera manager's type (vfunc +176) is 5, else 0. Type 5 is the passenger (carriage) camera: `CycleCamera` 0x18091C150 selects `SelectCarriageCamera` and tests the type against 5 (confirmed 2026-12-22); the cab camera is type 0. |

No return value is read.

## Behaviour
Only called if the script defines `OnCameraEnter`. Scripts use it to set controls such as `InCab`
and `InPass`, which their sound files test (Class 156: `pass > 0` sets `InPass`, else `cab > 0`
sets `InCab`).

## Timing
On the camera change, outside the script's `Update`. **Unverified:** which cameras raise it (cab
and passenger are assumed; the raiser of event 1 was not found, QUESTIONS Q57).

## Evidence
IDA `cControlContainer::onCameraEvent` 0x180baa680, `cConsist::MovedToCab` 0x180c27310 (calls
`setCabEnd` 0x180baedf0). Class 156 script `c156-dms-main.lua`.

## Open questions
- Which camera types raise it; whether type 5 is the passenger view; B end value.
