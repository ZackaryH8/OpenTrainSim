# Brakes

Status: draft (air, EP, dual, vacuum, dynamic, loco brake and the pipe along the train from IDA; the air brake
checked against captures of the first car only, the rest against no capture)

Everything here is *static* (IDA, `GameManagerVC64.dll`, image base `0x180000000`) unless it says traced.
No capture exercises the engine-side brake state: the traces only show scripts writing `TrainBrakeControl`.
Scripts are part of the picture: the Class 166 engine simulation script turns `ThrottleAndBrake` into
`TrainBrakeControl` steps 1 / 0.98 / 0.72 / 0.44 / 0, and the native code only ever sees that control.

## Classes

| Class | vtable | Role |
|---|---|---|
| `cEngineSimBraking` | 0x181294520 | base of a vehicle's brake: cylinder, force, hand brake, fade / lock |
| `cEngineSimAirBrake` | 0x181294b90 | air brake (triple valve / distributor); ctor 0x180bf7270 |
| `cEngineSimBrakeControl` | 0x181294cd8 | the driver's brake valve ("handle"): lever → brake pipe pressure; ctor 0x180bf8330 |
| `cEngineSimDualBraking`, `…EPBrake`, `…VacuumBrake`, `…DynamicBrake` | 0x181294d18 … | see their sections |
| `cEngineSimSteamBrake` | | force from boiler pressure, not read (needs steam) |
| `cBrakePowerSource` | 0x18129d988 | main reservoir; `0x180c4b4f0` draws air from it |

`cEngineSimBrakingBase::createBrakeAssemblyFromBlueprint` (0x180be97f0) chooses the class from the class of the
blueprint in `BrakeType` (its bool getters: +0 air, +8 vacuum, +16 / +24 EP / ECP, +32 dynamic, +40 steam), **not**
from `EquipmentType`: the 7F tender and the 10t brake van have a vacuum blueprint marked `eAirSinglePipe`, and are
vacuum braked. It also sets the full force (+0x08) once: `MaxForcePercentOfVehicleWeight / 100 · Mass`, kN, with the
blueprint `Mass` (tonnes), so cargo adds no brake force. `cRailVehicle::createBrakeAssembly` (0x180c0d930) makes the train brake (blueprint +64) or the
loco brake (+72). A vehicle has up to two (`TrainBrakeAssembly`, `LocoBrakeAssembly`).

## State (names the Lua `Get` / `Set` tables use, with offsets)

`cEngineSimBraking`: `CylinderPressure` 0x18, `BrakeForce` 0x1C, `HandBrakeSetting` 0x20,
`TargetCylinderPressure` 0x24, `EmergencyResPressure` 0x28, `TrainVacuumPipePressure` 0x2C,
`TrainAirPipePressure` 0x30, `MainResAirPipePressure` 0x38, `MainResVacuumPipePressure` 0x3C, `MaxUsablePressure` 0x40, `BrakeFade` 0x44, `BrakeLock` 0x48,
`RetainingBrakeState` 0x60, `AuxResPressure` 0x64, `MaxAuxResPressure` 0x68, `EmergencyBrakeTriggerRate` 0x70.

`cEngineSimBrakeControl`: `BrakePipePressure` 0x08, `BrakeControlState` 0x10, `LappedTrainPipePressure` 0x14,
`TargetBrakeCylinderPressure` 0x18, `OldTrainPipePressure` 0x1C, `EqualisingResPressure` 0x20,
`MaxUsablePressure` 0x24. Also 0x0C lever fraction, 0x28 and 0x20 as used by the update below.

## Blueprint fields (offsets inside the blueprint object)

- `cBrakeControlBlueprint`: `CabControlName` 0x08, `MaxQuickReleaseRate` 0x10, `EmergencyApplicationRate` 0x14,
  `MinimumReductionPressure` 0x18, `FullServicePressureDrop` 0x1C, `MaxPressureDropInNormalApplication` 0x20,
  `MinContinuousServiceReleaseRate` 0x24.
- Train air brake data (`cTrainAirBrakeDataBlueprint`): `EquipmentType` 0x08, `MaxForcePercentOfVehicleWeight` 0x0C,
  `Control` 0x10, `Handbrake` 0x28, `GraduatedRelease` 0x40, `ProportionalBrake` 0x44, `MaxReleaseRate` 0x48,
  `MaxApplicationRate` 0x4C, `MaxCylinderPressure` 0x50, `PressureForMaxForce` 0x54, `MaxSystemPressure` 0x58,
  `MinSystemPressure` 0x5C, `Distributor` 0x60, `EmergencyBraking` 0x78, `AuxiliaryBraking` 0x90,
  `PressureGainedFromOnePipePounds` 0xAC, `PressureUsedFromPipePerPoundGained` 0xA8, `RetainerType` 0xB0,
  `TripleValve` 0xB4, `TripleValveRatio` 0xB8, `RetainerSlowReleaseRate` 0xBC.
- Distributor: `NormalFullReleasePressure` 0x08… (see the property tables at 0x1815f8440).
- Emergency braking: `TriggerRate` 0x00, `ReservoirPressure` 0x04, `ReservoirCapacity` 0x08,
  `ReservoirVolumeMultiplier` 0x0C, `ApplicationRate` 0x10, `ChargeRate` 0x14. Auxiliary: `MaxChargingRate` 0x00,
  `MaxReservoirPressure` 0x04.
- Air system: `HasLowPressureTest` 0x14, `MinAirPressure` 0x04, `CutOutPressure` 0x08, `RestartPressure` 0x0C,
  `ReservoirVolume` 0x10, `MainResMaxAirPressure` 0x14.

The blueprint's virtual getters (train air data): +64 `MaxCylinderPressure`, +72 `PressureForMaxForce`,
+80 `MaxReleaseRate`, +88 `MaxApplicationRate`, +96 `MaxSystemPressure`, +104 `MinSystemPressure`,
+112 percent field, +120 `EquipmentType`, +144 `RetainerType`, +152 `TripleValve`, +160 `TripleValveRatio`,
+168 `RetainerSlowReleaseRate`, +176 `PressureGainedFromOnePipePounds`, +184 `EmergencyBraking`,
+192 `AuxiliaryBraking`, +200 `Distributor`.

## Air brake construction (0x180bf7270)

Cylinder pressure starts at 0; aux reservoir (0x64) at `MaxSystemPressure`; its maximum (0x68) is
`AuxiliaryBraking.MaxReservoirPressure` and its charge rate `AuxiliaryBraking.MaxChargingRate` (else
`MaxSystemPressure` and `MaxReleaseRate`). The emergency reservoir
takes `EmergencyBraking.ReservoirPressure`, `ChargeRate` and `TriggerRate` (0 without one).
`cEngineSimBraking`'s constructors (0x180bea1a0, 0x180bea260) start the pipe pressure (0x30) and three more
fields from the brake blueprint's +96 getter (`MaxSystemPressure` for the train air data).

## The lever layer: control value → handle state → lever fraction (`0x180bfa210`, `0x180bf9670`)

1. Read the control named by `CabControlName`: its notch identifier and the position `p` inside the notch
   (controls.md, "Notch state"). It need not be the lever the driver moves: a vehicle may name a
   virtual control that its script sets, and leave its `TrainBrakeControl` to be read only by the script.
   `EmergencyBrake` and `EmergencyStopReset` go to the named control too. One the vehicle lacks reads as the
   notch `CONTROL NOT FOUND` with `p` = 0 (0x180badc00), so state 0 with the brake off. A dual brake uses the
   control of its air half (0x180bfaa00).
2. Look the identifier up in this table; not found gives state 0 (and the name is kept for diagnostics):
   0 Direct, 1 MaxQuickRelease, 2 HoldLapped, 3 Hold, 4 SelfLapped, 5 NeutralHandleOff, 6 MinimalReduction,
   7 FullService, 8 Suppression, 9 Emergency, 10 GraduatedQuickRelease, 11 Release, 12 ReleaseLapped, 13 EPApply,
   14 EPHold, 15 Running, 16 GraduatedSelfLap, 17 Apply, 18 ContinuousService, 19 GraduatedSelfLapLimited,
   20 GraduatedSelfLapLimitedHolding, 21 GraduatedSelfLapLimitedKeepPressure, 22 Throttle.
3. Lever fraction (0x0C): states 1-9 give 0; states 11 (Release), 12 (ReleaseLapped) and 22 (Throttle) give
   `1 - p`; states 10 and 13-21 give `p`; anything else (state 0) gives `p`, and the state is stored as 0.
4. Entering state 9 (Emergency) and leaving it each raise an event on the global manager (vtable +176 / +184).

Real data: the Class 166 `TrainBrakeControl` has notches `Release` 0, `Direct` 0.1, `Emergency` 1.0, so the
script's 0.44 / 0.72 / 0.98 sit in `Direct` (p = (v - 0.1) / 0.9) and 1 is `Emergency` (its notch is empty:
p = 0/0). Most stock vehicles list some of Apply, Direct, Emergency, FullService, GraduatedSelfLap, Release,
Throttle (checked over 195 vehicle blueprints).

## Handle valve (`0x180bf86d0`, called from `0x180bec090` with `dt` and a pressure limit `lim`)

`lim` is the main reservoir pressure (`cBrakePowerSource` +0x0C). The call returns the air it added to the pipe,
which is what is drawn from the reservoir. Every call starts with the
lever layer (above), so state and fraction `f` are fresh. Fields of the control: pipe pressure `P` +0x08, `f` +0x0C,
state +0x10, lapped pressure `L` +0x14, a second lap pressure `X` +0x1C (states 19-21), `M` = `MaxUsablePressure`
+0x24, the pressure of the last call +0x20 (out). From the brake blueprint: `up` = `MaxReleaseRate` (+80), `dn` =
`MaxApplicationRate` (+88), `Pmin` = `MinSystemPressure` (+104); a bool getter (slot 0) that is constant true for
the air data. From the control blueprint: `QR` `MaxQuickReleaseRate`, `ER` `EmergencyApplicationRate`, `MR`
`MinimumReductionPressure`, `FS` `FullServicePressureDrop`, `ND` `MaxPressureDropInNormalApplication` (written
once, state 17), `CR` `MinContinuousServiceReleaseRate`.

`toward(T)`: P moves to T by at most `up·dt` rising and `dn·dt` falling. Before the switch, every state except
2, 4, 8, 18, 19, 20 sets `L = P` (so `Hold` and the rest lap at the pressure they entered with).

| State | Rule (`f` set as shown, else left) |
|---|---|
| 0 Direct | `toward((1 - f)·min(M, lim))` |
| 1 MaxQuickRelease | `f = 1`; if `lim > P`: `P += min(QR·dt, M - P, lim - P)` |
| 2 HoldLapped, 3 Hold | `f = 0`; P unchanged |
| 4 SelfLapped | `f = 1`; `toward(L)` |
| 5 NeutralHandleOff | `f = 1`; P unchanged |
| 6 MinimalReduction | `f = 1`; `toward(M - MR)`, P kept at 0 or more |
| 7 FullService | `f = 1`; `toward(M - FS)` |
| 8 Suppression | `f = 1`; target `min(L - FS, M - MR)`; falls by at most `min(P, dn·dt)`, never rises; then `P = max(P, Pmin)` |
| 9 Emergency | `f = 1`; `P -= min(P, ER·dt)` |
| 10 GraduatedQuickRelease | `f = 1 - f`; if `lim > P`: `P += min(QR·dt·f, M - P, lim - P)` |
| 11 Release, 12 ReleaseLapped, 22 Throttle | `P += min(up·dt·f, M - P)`, but only if `lim > P` and then by at most `lim - P` |
| 13 EPApply | `toward(M)` |
| 14 EPHold | nothing (an empty call) |
| 15 Running | if `lim > P`: `P += min(0.66·up·dt·f, M - P, lim - P)` |
| 16 GraduatedSelfLap | `c = min(M - Pmin, lim - Pmin)`; target `min(M - MR, M - c·f)`; `toward(target)` |
| 17 Apply | `P -= min(P, dn·f·dt)`; if `ND = 0`: `ND = M - Pmin` (when that is not 0) |
| 18 ContinuousService | `P -= min(dt·f·dn + CR, P - (L - FS))`; then `P = max(P, Pmin)` |
| 19 GraduatedSelfLapLimited | `t = L - ((FS - MR)·f + (M - FS) - MR)`. If `t > X`: `P += min(up·dt, M - P, lim - P)` and `X = L - FS`. Else, if `t < P`: `P -= min(P, dn·dt, P - t)` and `X = P`. Then P is clamped to `Pmin ..= M` |
| 20, 21 (…Holding, …KeepPressure) | `t = L - ((FS - MR)·f + MR)`; if `t < P`: `P -= min(P, dn·dt, P - t)` and `X = P`; clamp to `Pmin ..= M` |

After the switch: `X = P` unless the state is 19 or 20; the old pressure +0x20 is `P`. Static reading only: not
checked against any capture (no capture drives the engine-side valve).

## Main reservoir, compressor, exhauster

- **Draw** (`cBrakePowerSource::drawAir`, 0x180c4b4f0): `V = ReservoirVolume · 1728`; adding `c` psi to the pipe
  leaves `p' = (V·p - min(c · k, V·p)) / V`, `k` the object's 0x08 field (500 fits the capture). Only for air
  brakes (blueprint bool getter 0), so the vacuum release states are not limited by the reservoir.
- **Compressor** (`cModernCompressorEjector::vf1`, 0x180c4d120): on when below `RestartPressure`, until at least
  `CutOutPressure`; `p += PowerRating · dt / ReservoirVolume`, not clamped. `PowerRating` is the first compressor's.
- **Exhauster**: each adds `PowerRating` (`SpeedUpPowerRating` while the brake lever is in state 10 or
  `HighSpeedExhaustControl` > 0) to the vacuum brake's +0x2C up to `MaxSystemPressure`; the last one wins, they
  are not summed. The valve's pipe then overwrites +0x2C at the end of `updateBrakeAssemblies`, so it has no
  effect where there is a driver's valve.

## Air brake per-step update (`cEngineSimAirBrake::update`, 0x180bf7380)

Order: `chargeAuxReservoir` (0x180bf7c20), `updateEmergencyReservoir` (0x180bf7e20), then `updateWithDistributor`
(0x180bf7530) if the blueprint has a distributor, else `updateTripleValve` (0x180bf7950); `updateRetainers`
(0x180bf7780) if `RetainerType` is not 0. Brake fields (bytes): cylinder 0x18, force 0x1C, target cylinder 0x24
(a floor), emergency reservoir 0x28, pipe 0x30, pipe trend 0x34 (1 release, 2 apply), main-reservoir pipe 0x38,
max usable 0x40, retainer state 0x60, aux reservoir 0x64, max aux 0x68, emergency charge rate 0x6C, aux charge
rate 0x74. `g` is `PressureGainedFromOnePipePounds`, `r` the `TripleValveRatio`. Checked by reading only.

- **Aux charge** (equipment type 3): if `main_pipe > aux` and `max_aux > aux`, `m = min(main_pipe - aux,
  dt·MaxChargingRate) / (g + 2)`, limited to `(min(max_aux, max_usable) - aux) / g` (not under 0); the main pipe
  loses `m`, the aux reservoir gains `g·m`. Type 2: the same from the train pipe, `min(dt·aux_rate, (pipe - aux)/2)`.
- **Emergency reservoir**: the code for types 2, 3, 6, 7 compares the reservoir with itself, so it never charges
  and never changes anything; `0x180bf7e20` only returns the pipe pressure.
- **Distributor**: the aux reservoir (and the emergency reservoir, if the distributor's `MaxEmergencyResPressure`
  is above it) charge from the main-reservoir pipe at their rates, gaining `g` per unit taken. Wanted cylinder
  pressure `w = clamp((NormalFullReleasePressure - pipe) · TrainPipeControlRatio, 0, d₁₄)` (`d₁₄` the distributor
  float at +0x14). Cylinder above `w`: falls by at most `dt·MaxReleaseRate`. Below: gains `min(w - cyl,
  dt·MaxApplicationRate) · ratio`, at most what the aux reservoir holds, which loses `gain / ratio`.
  Distributor floats: +0 `NormalFullReleasePressure`, +4 `FullServicePressure`, +8 `TrainPipeControlRatio`,
  +0xC `MaxEmergencyResPressure`, +0x10 `MaxAuxResPressure`.
- **Triple valve**: floor `= max(target cylinder, retainer)`; the retainer term is 20 (state 2, type 1) or 10
  (state 8, type not 0), only if the blueprint has `AuxiliaryBraking`. Release when `pipe >= aux` (sets trend 1):
  types 2 and 3 lower the cylinder by `dt·MaxReleaseRate` (graduated release: by at most `r·(pipe - aux)` and not
  under the floor); a floor above 0 then holds the cylinder up to `min(floor, aux)`. Otherwise (trend 2) it moves
  `min((aux - pipe)/(r + 1), dt·MaxApplicationRate, aux - cyl)` into the cylinder times `r` (cylinder at most
  `MaxCylinderPressure`) and takes that from the aux reservoir.
- **Retainers**: state 2 tops the cylinder up to 20, state 8 (type 2) to 10 (rate `MaxReleaseRate`), state 4
  lets it down at `RetainerSlowReleaseRate` while `pipe > aux`; refills come from the aux reservoir.
- **Force**: `F = MaxForce · min(1, cyl / PressureForMaxForce)`, 0 when `PressureForMaxForce <= 0`. The game then
  takes the larger of that and the hand-brake part (see "Hand brake, fade and lock").
- `cEngineSimBraking::calcBrakeForce` (0x180bea860, vtable +0xB8) is not a pressure step: it reads `HandBrake`,
  runs the update above, applies fade and lock, and writes the result into the vehicle's brake-force pair
  (`iEngineSim` +48, setters at +0x28 / +0x30). The per-vehicle driver `0x180bec090` calls it, runs the handle
  valve with `lim` = the main reservoir pressure (`cBrakePowerSource` +0x0C, held at `this+0x48`) and draws
  from that reservoir.

### Hand brake, fade and lock (`calcBrakeForce`, all kinds of brake)

- Each brake reads `HandBrake` from **its own vehicle's** controls every step, driven or not. A vehicle without the
  control keeps the setting it has (0 at the start). All 348 stock `HandBrake` controls checked default to 0.
- The update returns `max(cylinder force, hand brake force)`. The result is
  `max(that · (1 - BrakeFade), full force · BrakeLock)`: **fade weakens the hand brake too**, but not the lock.
- A dual brake uses the `Handbrake` of the half that is working.

## The pipe along the train (`cConsist::distributeBrakePipe`, 0x180c330b0)

Called from the consist update (0x180c1f070) when the consist is simulated. It takes the driven vehicle's pipe
pressures, vacuum pipe, main reservoir pipes, facing and brake fraction (`cRailVehicle::getBrakePipes`), then
steps each vehicle outward from the driven one: forward, then backward. Per vehicle
(`cRailVehicle::stepBrake`): the values are written into its brake (`setBrakePipes`), its brake fraction is set,
its brake updates, and the values passed on are read back from it if it has a train brake. So a change reaches
the whole train in the same step: **there is no lag along the train**.

- Brake fraction (vtable +120): air: cylinder / **`PressureForMaxForce`**, 1 above it (0x180bea690); vacuum: as its
  force; dual: the working half's.
- Set fraction (brake vtable +128): air: force = max · fraction, cylinder = max cylinder · fraction
  (0x180bea720); vacuum: chamber = max · (1 - fraction) (0x180bfb9f0). The vehicle's own update then runs from
  there.
- The two do not undo each other. Each vehicle's cylinder starts the step at the previous one's times
  `MaxCylinderPressure / PressureForMaxForce`, then moves towards its own wanted pressure by at most one step of its
  rate. With 72.5 / 51 psi (Class 66 pack wagons) 20 psi becomes 28, 40, 57, 72.5: a light application is full after a
  few wagons. With 68 / 72.5 (HST Mk3s) it fades along the train. 60 of the 230 stock train air brake entries looked
  at have unequal values. Static reading, not captured.
- A consist that is not simulated gets fraction 1 (`setBrakesUnsimulated`, 0x180c33570).

## Loco brake (`LocoBrakeAssembly`)

- **Same classes as the train brake.** `cRailVehicle::createBrakeAssembly` (0x180c0d930) takes the train blueprint
  (+64) or the loco blueprint (+72); `setBrakeAssembly` (0x180c08bd0) stores it at vehicle +128 (train) or +136
  (loco). Own `Control`, own handle valve, own `MaxForcePercentOfVehicleWeight`.
- **Rule** (`updateBrakeAssemblies`, 0x180bec090). A loco brake without a control is left alone. `P_own` = the loco brake's `vf7`: with `ProportionalBrake`,
  `min(max cylinder · f, reservoir)`, else 0; `f` is the train pipe's drop, `clamp((M - P) / M, 0, 1)`
  (0x180beb140). With a loco control: with a train control too, `P_own = max(P_own, M_loco - P_loco)` (a steam
  brake takes the pipe pressure instead); without one, `P_own = M_loco - P_loco` (a vacuum loco
  brake: `P_loco`). Then the loco cylinder is `max(P_own, P_train)`. `P_train` is the train brake's cylinder or chamber,
  except with a **dual train brake working on vacuum and an air loco brake** (Class 47): then it is
  `P_own / M_train · M_loco`, `M_train` the air handle's `MaxUsablePressure`, so a released vacuum chamber does not
  apply the loco brake. A plain vacuum train brake has no such exception. So the train brake applies the loco brake, and the loco valve never adds to it.
- **Order**: the loco brake's force is worked out first, by its own update (triple valve) from the cylinder set in the
  last step; then the train brake's, the valves, and the new loco cylinder. The loco valve's pipe pressure is not
  copied into the loco brake's own pipe (0x30), which stays charged.
- **Which vehicles' valves run.** In `updateBrakeAssemblies` the *train* brake's handle valve (and its air draw) runs
  only when the vehicle is the driven one (the compare of the owner with the consist's driven vehicle). The *loco*
  brake's `updateHandleValve` and draw are **not** gated: every vehicle that has a loco brake assembly with a control
  works its own valve from its own control value. Only the driven vehicle's controls receive player input, so in
  double heading the other loco's lever stays where it is (its default) and `P_own` is computed from that.
- **Force**: the traction update (electric 0x180bfe620, diesel 0x180bff7b0 and their callers) hands
  `applyBrake` the largest of the train brake force, the loco brake force and the dynamic brake force.
- `cEngineSimComponent::applyBrake` (0x180bcf650) splits that equally over the bogies; the sum is unchanged.

## Vacuum brake (`cEngineSimVacuumBrake`)

The state is the chamber and the pipe, in **psi of vacuum**. The blueprint is in inches of mercury and its getters
multiply by 0.4911541: `MaxCylinderPressure`, `PressureForMaxForce`, `MaxSystemPressure`, `MinSystemPressure`, and
`MaxReleaseRate` / `MaxApplicationRate` as the handle valve reads them. **Not** converted: those two rates in the
chamber's update below (it reads the fields directly), and everything in `cBrakeControlBlueprint` (`FullServicePressureDrop`,
`EmergencyApplicationRate`, ...). So the chamber moves about twice as fast as the blueprint's number says: 21 inches at
`MaxApplicationRate` 5 is a full application (to `PressureForMaxForce` 1) in 1.96 s, not 4 s.

- Init (`vf27`): chamber = `MaxCylinderPressure`.
- Update (0x180bfbc90): pipe above chamber (release): `m = min(2·pipe, dt·MaxReleaseRate, pipe - chamber,
  max - chamber)`; chamber gains `m`, pipe loses `m/2`. Otherwise the chamber loses
  `min(dt·MaxApplicationRate, chamber - pipe)`.
- Force: if `PressureForMaxForce <= chamber`: `F_max · (max - chamber) / (max - PressureForMaxForce)`, else
  `F_max`; the hand brake as for air. The brake fraction (0x180bfba50) is the same formula.

## Dual and EP

- The factory (0x180be97f0) makes `cTrainDualBrakeBlueprint` into `cEngineSimDualBraking` (ctor 0x180bfa5b0): a
  vacuum child (+96) and an air child (+104), both with force = the air percent / 100 · mass. The driver's
  control is the air child's.
- Update (0x180bfa880): the pipes are copied to the children; the air child steps; the vacuum child's pipe is
  set to `max_vac · (1 - air fraction)` (when air is used, or the vacuum child has a control of its own; otherwise it keeps the train's vacuum pipe); the vacuum child steps; the
  force is the air child's if air is used, else the vacuum child's. Air is used (+112) when the consist has no
  vacuum-only vehicle (0x180bea4c0). The fraction set along the train acts on the outer object only,
  not on either child, and changes the children make to their pipes are not copied back.
- So on vacuum a dual driven vehicle's vacuum pipe is never lowered (its valve writes the air pipe), and a dual coach
  without a vacuum control behind it stays released and hands on fraction 0.
- EP and ECP make `cEngineSimEPBrake`, whose update is the air brake's (only the destructor differs).

## Dynamic brake (`cEngineSimDynamicBrake`)

Ctor 0x180bfae80, update 0x180bfaf30. Force = `MaxForce` (klbf) · 4.448222 kN. Control `DynamicBrake` under
1e-5 zeroes a timer; else the timer runs, and after `DelayBeforeEngaging` seconds the force is
`F_max · BrakeEffortVsSpeed(v in mph) · control`. The cut-in / cut-out speeds (`AutomaticCutInSpeed`,
`MinimumUsableSpeed`) have no effect: their state starts at -1 and nothing moves it. `MaxResistorCurrent` is for
the ammeter only. With several `DynamicBrakesSystem` entries the last wins. Example curve (BR 155): (2, 0),
(3.5, 1), (35, 1), (75, 0.5), (90, 0).

## Power, emergency, failures, gauges

- **Power cut**: with `CylinderPressureForBrakeToCutPower` > 0, traction is 0 while the train or loco cylinder
  is above it (0x180bfe620, 0x180bff7b0).
- **Diesel**: with the control of the loco brake's valve above 0 and the throttle changed or above 0,
  `DynamicBrake` is set to 0. Without a loco brake valve this does not happen.
- **Anti-slip**: with `AntiSlipBrakeCylinderPressure` > 0 and control `AntiSlip` > 0, both brakes'
  `TargetCylinderPressure` (a floor) is that value, else 0 (0x180bfcda0).
- **`EmergencyBrake`** > 0 (0x180bfcda0, `applyEmergencyBrake` 0x180bf8530): the train brake's control goes
  to the end (position 1) of the first of these notches it has: `Emergency`, `Apply`,
  `GraduatedSelfLapLimitedHolding`, `GraduatedSelfLapLimited`, `GraduatedSelfLapLimitedKeepPressure`, `GraduatedSelfLap`, `EPApply`, `Direct`, `ContinuousService` (0x180bfa520, list set up at 0x18059ac10; `Emergency`
  if it has none). `CombinedThrottleBrake` goes to its notch of the same name, if any. Both are there at once:
  `SetCurrentNotch` writes the value as well as the target. Without a brake valve on the vehicle nothing moves.
- **`EmergencyStopReset`** > 0: set back to 0, throttle zeroed (`CombinedThrottleBrake` if the vehicle has one, which
  needs a brake valve to move; else `Regulator`), then the brake valve's control set to 0 in either case
  (0x180bf9350).
- **`SetBrakeFailureValue`** (0x180c123c0 → train brake `vf11` 0x180bea370): `BRAKE_FADE` and `BRAKE_LOCK`, any
  case; the train brake only.
- **Gauges** (`registerPressureGauge`, 0x180bef8d0): each is registered as `<name>PSI`, `<name>BAR` and
  `<name>INCHES`, for `BrakePipePressure`, `AirBrakePipePressure`, `EqReservoirPressure`,
  `TrainBrakeCylinderPressure`, `LocoBrakeCylinderPressure`, `MainReservoirPressure`,
  `VacuumBrakePipePressure`, `VacuumBrakeChamberPressure`. The registration (`cEngineSimBraking::vf37`, per vehicle with an assembly: train
gauges when called with true, `LocoBrakeCylinderPressure` with false) is the only code that names them; no writer of
the `<name>PSI/BAR/INCHES` values was found by string, so the values are probably computed when the control is read
(the cab gauge lookup `sub_180F03E80` tries the plain name, then `PSI`, `BAR`, `INCHES`).

## Checked

Capture `capture-20261220-165941` (Class 166, three cars; only the first car reports pressures): the handle at
0.44 and 0.72 (state `Direct`, `p = (v - 0.1) / 0.9`) gives a cylinder of 1.133 and 2.066 bar. The maths above gives
the same from the blueprint alone: handle valve target `(1 - p)·43.5` psi, distributor `wanted = 43.5 - pipe`
(`TrainPipeControlRatio` 1), 43.5 psi = 3 bar, so 16.5 psi = 1.14 bar and 30 psi = 2.07 bar. The main reservoir
gauge reads 140 psi = 9.65 bar. After release the cylinder falls to 0 in about 4 s (release rate 15 psi/s from
43.5 psi gives 3 s). 1 bar = 14.5038 psi.

## Checked against the second capture (`brake-3car-get-20261220`)

Class 166, first car, handle in `Direct` at 0.44 and 0.72, released, repeated: the cylinder rises 19.7 psi/s
(`MaxApplicationRate` 20) and falls 15 psi/s (`MaxReleaseRate` 15), as the distributor step says. The main
reservoir (`MainReservoirPressureBAR`):

- **Draw**: it loses nothing while the cylinder rises, and 0.2894 psi for every psi the cylinder lets go
  (4.756 psi for a release of 16.43 psi, 8.67 psi for 29.97 psi): `drawAir` with `k` = 500 over `V` = 1728 ·
  `ReservoirVolume` (1.0). Taken as the first car's cylinder; the other cars are not measurable (their gauges
  are never written).
- **Compressor**: it starts when the reservoir is under `RestartPressure` (120 psi = 8.27 bar) and stops at
  `CutOutPressure` (140 psi = 9.653 bar), adding 3.5 psi/s, the `PowerRating` of the `cCompressorBlueprint`
  (measured 3.44 to 3.51).
- The eight forms of `Call("Get", a, b)` tried from the Class 166 engine script (see lua-api/Get.md) all
  return nothing; no per-car pipe pressure came out of this capture.

## Enumerations (from the game's string tables)

`EquipmentType`: 1 `eSteam`, 2 `eAirSinglePipe`, 3 `eAirTwinPipe`, 4 `eVacuumSinglePipe`, 5 `eVacuumTwinPipe`,
6 `eElectroPneumatic`, 7 `eElectronicallyControlledPneumatic`, 8 `eAirPiped`, 9 `eVacuumPiped`.
`RetainerType`: 0 `eNoRetainer`, 1 `e3PositionRetainer`, 2 `e4PositionRetainer`.
Distributor field +0x14 is `EmergencyApplicationPressure` (the most cylinder pressure it asks for).
0 is `eAir`, the usual type of a loco-only air brake (table at 0x181620ce8).
Hand brake force = `MaxForce` (pounds force) · 4.4482 · `HandBrake` · 0.001 kN; how it combines with the cylinder force
is under "Hand brake, fade and lock".
Blueprint example (Class 166, `TrainBrakeAssembly`): `cTrainAirBrakeDataBlueprint` inside `BrakeType`, with
`Control` (`cBrakeControlBlueprint`), `Distributor`, `EmergencyBraking`, `AuxiliaryBraking`, `Handbrake`; the main
reservoir is the sub-system's `AirSystem` (`cBrakeAirSystemBlueprint`).

## Stock data used

Dynamic: Class 91. Dual with an air loco brake: Class 47 (Liverpool–Manchester). EP: BR 155 (`EquipmentType`
`eAirTwinPipe` in an EP data blueprint). Vacuum: Class 101 trailer, whose `TrainBrakeAssembly` is in the vehicle
blueprint and has an empty `Control`.

## Open

- No capture of any follower's pressures, of vacuum, dual, EP, dynamic or loco brakes.
- The code writing the gauge controls (not found by string, see Gauges). The brakes work
  in psi, vacuum too, so the three forms are probably conversions of that.
- `cEngineSimSteamBrake`.

## IDA references

| Name | Address | What is there |
|---|---|---|
| `cEngineSimBrakeControl::getBrakeStateFromIdentifier` | 0x180bf9670 | identifier → state 0-22 |
| `cEngineSimBrakeControl::getIrregularNotchedControlValue` | 0x180bf94a0 | identifier and position of the lever |
| `cEngineSimBrakeControl::readLever` (the lever layer) | 0x180bfa210 | state and lever fraction |
| handle valve | 0x180bf86d0 | pipe pressure per state |
| air brake ctor / update | 0x180bf7270 / 0x180bf7380 | and the five steps named under the update section |
| `cEngineSimBraking::calcBrakeForce` | 0x180bea860 | hand brake, fade, lock |
| brake fraction get / set (air) | 0x180bea690 / 0x180bea720 | vtable +120 / +128 |
| the same (vacuum) | 0x180bfba50 / 0x180bfb9f0 | |
| vacuum blueprint getters | 0x180698890, 0x1806b98a0, 0x180698910, 0x1806b9280, 0x1806988e0, 0x180698860 | times 0.4911541 (0x181625c60) |
| `cEngineSimBrakeControl::setMaxUsablePressure` | 0x180bf9c70 | charges a control to the system pressure |
| engine brake update (`updateBrakeAssemblies`) | 0x180bec090 | runs both assemblies' handle valves and draws; sets the loco cylinder |
| `cConsist::distributeBrakePipe` / `drivenVehicleBrakePipes` | 0x180c330b0 / 0x180c56770 | pipe along the train |
| `cRailVehicle::stepBrake` / `setBrakePipes` / `getBrakePipes` | 0x180c08d00 / 0x180c08ee0 / 0x180c08c50 | one vehicle of it |
| `cBrakePowerSource::drawAir`, compressor | 0x180c4b4f0, 0x180c4d120 | main reservoir |
| `createBrakeAssemblyFromBlueprint` | 0x180be97f0 | class per blueprint |
| `cEngineSimDualBraking` ctor / update | 0x180bfa5b0 / 0x180bfa880 | dual |
| `cEngineSimVacuumBrake::update` | 0x180bfbc90 | vacuum |
| `cEngineSimDynamicBrake` ctor / update | 0x180bfae80 / 0x180bfaf30 | dynamic |
| `cEngineSimBrakeControl::applyEmergencyBrake` / `applySafetyBrake` / `releaseBrakeControl` | 0x180bf8530 / 0x180bf8600 / 0x180bf9350 | move the valve's control (blueprint +0x08, through the valve's +0x28) |
| `cEngineSimBrakeControl::findEmergencyNotch` | 0x180bfa520 | the nine notches |
| `cControlContainer::GetControlNotchState` | 0x180badc00 | notch of a control by name; `CONTROL NOT FOUND` |
| `cEngineSimDieselOrElectricBase::updateBrakeControls` | 0x180bfcda0 | emergency, reset, anti-slip |
| `cRailVehicle::setBrakeAssembly` | 0x180c08bd0 | builds the train (+128) or loco (+136) brake |
| `cEngineSimComponent::applyBrake` | 0x180bcf650 | force to the axles |
