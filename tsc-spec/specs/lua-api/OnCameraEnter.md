# OnCameraEnter

Status: draft
Script types: engine (rail vehicle scripts)
Direction: called by game (callback)
Subsystem: cab controls (`cControlContainer`)

## Called by
`cControlContainer::SetLocation(1)` when the camera comes into the vehicle.

## Signature
`OnCameraEnter(cabEnd, passenger)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| cabEnd | number | The vehicle's cab end : 1 = A end, 2 = B end, 0 on a vehicle the player does not drive. `cConsist::MovedToCab` gives the vehicle moved into its end and every other vehicle of the train 0. |
| passenger | number | 1 if the camera is the passenger (carriage) one, type 5; else 0 |

No return value is read.

## Behaviour
Only called if the script defines `OnCameraEnter`. Scripts use it to set controls such as `InCab`
and `InPass`, which their sound files test (Class 156: `pass > 0` sets `InPass`, else `cab > 0`
sets `InCab`).

## Timing
Only the cab view and the passenger view raise it: both use the class `cCabCameraUpdate`. It comes at the camera's first
update after it is chosen, while the game is running, outside the script's `Update`. The head-out view and every other camera count as outside.
Going to the next carriage makes a new camera, so the old carriage hears `OnCameraLeave` and the new one `OnCameraEnter`.
It goes to the vehicle the camera is in; an engine passes it on to its other cab too.
The sounds' "in the cab" flag is set at the same moments, so it holds in the passenger view as well.

## Evidence
IDA: `cCabCameraUpdate` first update 0x180982CB0, end 0x180982F70; `cControlContainer::SetLocation` 0x180BAA680 (1 in, 2
out); `cConsist::MovedToCab` 0x180C27310 (its trace names the ends "AEnd" and "BEnd"; end 2 turns the cab camera
round in `cCameraManager::vf34` 0x180918BD0). Class 156 script `c156-dms-main.lua`.

## Open questions
- None.
