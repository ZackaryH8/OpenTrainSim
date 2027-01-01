# Train physics

Status: draft (electric traction, resistance and gradient traced; adhesion and diesel traction static only)
Related Lua API: [GetSpeed](lua-api/GetSpeed.md), [GetAcceleration](lua-api/GetAcceleration.md), [GetTractiveEffort](lua-api/GetTractiveEffort.md), [GetGradient](lua-api/GetGradient.md), [GetConsistTotalMass](lua-api/GetConsistTotalMass.md)
Evidence (traction): the electric formula was computed from each update's speed and `ThrottleAndBrake` and compared with `GetTractiveEffort`: of 9,796 readings, 99% agree within 0.00001; with the lever held steady the mean difference is 0.000002 (0.00027 with 2.23694).
Evidence: capture `capture-20261218-221716` (Class 375, three scripted vehicles: driven forward, stopped, reversed, stopped) with `tq series ... GetSpeed:ret GetAcceleration:ret GetTractiveEffort:ret GetControlValue/SpeedometerMPH:ret --script <vehicle>`. Points marked *static* come from static analysis only.

Evidence (resistance): straight-line fits to speed in the same capture (`tq series ... --every 0.05`), and the Class 156 run of `capture-20261218-232552`. See "Checks" under Resistance.

Evidence (gradient): captures `physics-gradient-c166-20261219` (stock Class 166, Liverpool Lime Street to Mossley Hill, probe in `tools/probe/`) and `physics-gradient-limit-c166-20261219` (the same train, Manchester Oxford Road towards Halewood) with `tq series ... GetSpeed:ret GetGradient:ret GetTractiveEffort:ret --every 0.1`.

## Purpose
What speed, acceleration and pulling force a train reports to scripts and gauges, how those
numbers behave while moving and at rest, and what slows the train down.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| Vehicle velocity | m/s, 3D | any | physics simulation |
| Vehicle forward direction | unit vector | - | vehicle placement |
| Time step `dt` | s | see [script lifecycle](script-lifecycle.md) | game tick |

## Outputs
| Output | Units | Range | Consumer |
|---|---|---|---|
| Vehicle speed | m/s, signed | any | `GetSpeed` |
| Consist acceleration | m/s², signed | any | `GetAcceleration` |
| Tractive effort | proportion, signed | seen: -0.63 to 0.63 | `GetTractiveEffort` |
| `SpeedometerMPH` | mph, never negative in the capture | 0 and up | cab gauge, `GetControlValue` |

## Behaviour
1. **Speed** is the length of the vehicle's 3D velocity. It is negative when the velocity
   points against the vehicle's own forward direction (*static*; signs match the capture):
   `speed = sign(v · forward) · |v|`.
2. The sign belongs to the vehicle, not the train. The two end vehicles of the Class 375 face
   opposite ways and report opposite signs at the same moment.
3. Vehicles of one train differ slightly, by about 0.001 m/s in the samples compared.
4. **Acceleration** is the consist's, not the vehicle's: all three vehicles report the same value
   with the same sign. It is a mean of the last 5 ticks (*static*):
   `a = (1/5) · Σ (V_n - V_(n-1)) / dt_n`, with `V` the consist speed.
   If `dt` is 0, that tick counts as 0.
5. **Tractive effort** is a signed proportion, not a percentage. It is the force divided by the
   vehicle's maximum, where the maximum is stored in pounds-force and converted with
   1 lbf = 4.4482216 N (*static*). It has the vehicle's sign, like speed, and is 0 when coasting
   or braking. See Traction.
6. **Speedometer**: the game writes `Speedometer` = `|speed|` (m/s), `SpeedometerMPH` = `|speed| · 2.23694`,
   `SpeedometerKPH` = `|speed| · 3.6`, `Accelerometer` (the consist's acceleration) and then the engine's own
   dials (`Ammeter`, and for diesels the two below) into **every** engine of the train each tick, from that
   engine's own speed (*static*: `cEngineSimLocoBase::update` runs the engine's controller first thing).
   Every diesel, geared and hydraulic ones too, writes for each power unit `RPM`, `RPM2`, ... = its RPM
   (`cEngineSimDiesel::update` 0x180bffb40) and `RpmDial`, `RpmDial2`, ... = RPM / `MaxRpm`, so 0 to 1
   (`cEngineSimDiesel::setDialValues` 0x180c008c0) (*static*).
   Scripts do not have to: the Just Trains S stock reads them, for its sounds and speed screen.
7. **A stopped train does not reach zero.** See Edge cases.

## Traction: electric vehicles
Settings come from the engine simulation blueprint. Checked with the Class 375, where they are:
`MaxForce` 15, `MaxSpeed` 110, speed curve 42 up to 25 mph falling to 37 at 30 and 28 at 40.

1. The force of one vehicle is
   `F = d · T · curve(2.25 · |v|)`
   - `T`: the `Regulator` value from 0 to 1 (divided by its maximum).
   - `v`: vehicle speed in m/s. The curve's X axis is mph, and the game converts with **2.25, not
     2.23694**. Using the exact factor gives measurably wrong forces.
   - `curve`: `TractiveForceVSpeed`, force in kN, straight lines between points. Outside the
     listed points the nearest end value applies (*static*).
   - `d`: direction, +1, 0 or -1. Only the sign of `Reverser` counts, not its size (*static*). It
     is flipped for vehicles facing the other way.
2. `GetTractiveEffort` returns `F / (4.4482216 · MaxForce)`: `MaxForce` is in thousands of
   pounds-force. For the Class 375 at full throttle and low speed: 42 / 66.72 = 0.629465.
   It can therefore stay well below 1 at full power, and nothing in the formula caps it at 1.
3. There is no build-up: force follows the throttle at once. `TractiveEffortVThrottle` and
   `MaxForce` do not limit an electric vehicle's force; they only affect its current (*static*).
   With both curves topping out at 42 here, the capture cannot confirm this.
4. Force is 0 when (*static*):
   - the engine is not in its running state, or has no power supply;
   - the vehicle has the brake power cut enabled and cylinder pressure of the train or loco brake
     is above `CylinderPressureForBrakeToCutPower` (30 for the Class 375).
5. Near top speed the force is reduced (*static*). With `m = MaxSpeed / 2.25` in m/s, when
   driving in the direction of travel and `|v| > 0.9 m`:
   `F' = F · (m - |v|) / (0.1 m)`. It reaches 0 at `m` and is not stopped there, so above `m`
   it pushes back. `GetTractiveEffort` reports `F`, without this reduction.
6. Current is `MaxCurrent · |F| / (4.4482216 · MaxForce)`, after the limits of diesel rule 2
   (*static*).

## Traction: diesel-electric vehicles
Read from IDA (`cEngineSimDieselElectric::calcTractiveForce`, `cEngineSimDieselOrElectricBase::limitAndRampForce`,
`cDieselPowerUnit::updateRpmAndPower`). Rules 2 and 3 were run on the game's code with `tools/oracle`; no capture.

1. Demand force (kN): `F = min(P / |v|, curve(2.25 · |v|))`, `P` the sum of what the power units deliver (kW), `curve` the
   `TractiveForceVSpeed` table. With no field-divert stages the curve is used as it stands; with stages, each unit whose
   threshold lies above `2.25 · |v|` shares the power instead (not studied). If `P < 1` the force is 0.
   `F` is then multiplied by the drive direction (see "Which way a vehicle faces"), and is 0 when `Reverser` is 0.
2. Each unit's RPM and power. `rate` is `MaxRpmChangePerSecond`, `MaxPower` (hp) the **engine** blueprint's:
   - RPM target without thyristor control: `idle + throttle · (max - idle)`.
   - With it: `min(max, idle + (max - idle) · P_want / (0.7457 · MaxPower))`, `P_want = |v| · throttle · 4.4482 · MaxForce`
     kW. Below 2 m/s instead `P_want = throttle · MaxForce / u · 0.7457 · MaxPowerAtRail`, `u` a unit blueprint
     field at +0x4C (inside its gearbox, no property of the file; not identified). So with thyristor control the throttle scales the force limit, not the curve.
   - RPM moves by `min(|target - rpm|, rate) · dt`: at `rate` while far off, then closing on the target.
   - `x = (rpm - idle) / (max - idle) · PowerProportion` (`PowerProportion` is set to 1), and
     `P_unit = 0.7457 · MaxPower · 1.25 · (1.4x - 0.6x²)` kW: `0.7457 · MaxPower` at full RPM. `P` of rule 1 adds
     this up over the units. `MaxPowerAtRail` is not used except in the figure below 2 m/s.
   - A diesel-electric unit below its `ActivationSpeed` gets a target of 0 and is not updated.
3. Then the limits and the ramp, applied to the signed force (`limitAndRampForce`):
   - with `HasThyristorControl`: clamp to `±4.4482 · MaxForce`;
   - without it: clamp to `±TractiveEffortVThrottle(100 · throttle)` (an empty curve gives 0; a value of -1
     means no clamp);
   - the force may grow in magnitude from 0 (or in its own direction) by no more than `4.4482 · MaxForce / TimeToGetToMaxForce`
     per second; reductions and sign changes are immediate. With a time of 0 or less a step grows it by
     `(new - last) · dt`, so it still builds up, over about a second.
4. Electric rules 4 and 5 also apply.
5. There is no separate "start-up" model for force, but `cEngineSimDiesel::updateStartupProcess` runs the start sequence
   (engine state 2 = running); out of fuel the unit sets the state to 3 and delivers nothing. Fuel use:
   [scenarios.md](scenarios.md), "Freight and fuel".

## Traction: diesel-geared and diesel-hydraulic vehicles
Read from IDA (`cEngineSimDieselGeared::calcTractiveForce`, `cDieselGearedPowerUnit::calcGearForce`,
`cDieselGearedPowerUnit::updateGearSelection`). `cDieselHydraulicSubSystemBlueprint` (Class 166) uses exactly the geared code:
the vtable of `cEngineSimDieselHydraulic` shares the geared slots (force, gear selection, `vf25`/`vf32`/`vf33`).
Diesel-electric's curve is **not** used; the gear list and RPM matter.

1. Each power unit has a gear list (entries: top speed at +4, tractive effort at +8; units assumed mph and kN) and a current gear `g`
   (0 = neutral). Auto selection (read quickly, details unconfirmed) (when the `GearLever` is not scripted): at throttle > 0, shift up when `2.25 · |v|` reaches the
   current gear's top speed (the unit's own tolerance field), shift down when it falls below the previous gear's top speed;
   at zero throttle step down one gear per update.
2. RPM `n` moves towards a target at a bounded rate (idle RPM to max RPM), never below idle. The target is
   `idle + throttle · (max - idle)`, or in the "scripted gear lever" case taken from `cSimLiteEngineDiesel`. With a gear engaged
   and the reverser at 0 the RPM is instead tied to speed: `n = 2.25 · |v| / topSpeed(g) · maxRPM`.
3. Force of one unit (kN), only when gear `g > 0`, the reverser is non-zero, and `|v| < topSpeed(g) / 2.25`:
   `F_u = (n / maxRPM) · E · effort(g)`, where `E` is the `TractiveEffortVsGearProportion` curve evaluated at
   `(2.2369 · |v| - top(g-1)) / (top(g) - top(g-1))` when the blueprint has that curve, else 1. Otherwise `F_u = 0`.
   The unit also reports power `0.7457 · MaxPowerAtRail · n / maxRPM` kW (for the gauges).
4. Total `F = min(4.4482 · MaxForce, 4.4482 · MaxContinuousForce, Σ F_u)`, then multiplied by the drive direction and passed
   through `limitAndRampForce` as for diesel-electric (thyristor clamp or `TractiveEffortVThrottle`, ramp by
   `TimeToGetToMaxForce`). `TractiveForceVSpeed` is not read.
5. Gaps: the exact meaning of the unit tolerance field for shifting, and the units of gear speed (mph assumed from the `2.25`/`2.2369`
   factors), are not confirmed.

## Which way a vehicle faces
Each rail vehicle has a one-byte flipped flag (`cRailVehicle` +0x15C; accessors `cRailVehicle::GetFlipped`/`SetFlipped`/`ToggleFlipped`;
saved as `IsFlipped` per consist entry, the editor's flip actions toggle it). A flipped vehicle faces against the consist's
forward direction: it swaps its two end followers (`cRailVehicle::vf11`, index 0/1 swapped) and its bogie axle offsets are mirrored.
Traction direction `d` comes from `cEngineSimLocoBase::getDriveDirection`: sign of `Reverser`, negated when the engine's vehicle
and the vehicle that holds the cab controls have different flipped flags (and in one more case, a vehicle type test at +480 = 2,
not studied). So `reversed` of a car = its `IsFlipped`; the lead vehicle defines "forward" and the others compare to it.

## Resistance: drag and rolling
Worked out for each vehicle, each physics step. Masses in tonnes, speeds in m/s, forces in kN.

1. `R = 0.5 · 0.00171 · Cd · s · v² + Crr · 9.81 · m`, acting against the motion.
   - `Cd`: `DragCoefficient`; `Crr`: `RollingFrictionCoefficient`; `m`: vehicle mass, from `Mass`.
     All three are in the vehicle blueprint. A `Mass` of 0 is taken as 40 (*static*).
   - `v`: speed of this vehicle along its own forward direction.
   - `s`: 1 for an exposed end, otherwise 0.6. See rule 2.
2. `s` is 1 in two cases only:
   - the first vehicle of the consist, when it moves **forwards** in its own frame;
   - the last vehicle of the consist, when it moves **backwards** in its own frame.

   The test uses each vehicle's own direction, not the train's. With end vehicles facing
   outwards, as in most multiple units, both ends get 1 one way and both get 0.6 the other way.
   This looks like an oversight in the original, but the traces agree with it.
3. Below 0.1 m/s the rolling part is multiplied by `v` (*static*). It does not blend in: it drops
   to a tenth as the speed falls through 0.1 m/s, then fades towards 0 with the speed.
   A nearly stopped train therefore has almost nothing slowing it. See Edge cases.
4. There is no term in plain `v`, and no curve resistance or starting resistance in this
   formula (*static*).

Typical values: in a sample of 247 vehicles, 110 use `Cd` 2.6 with `Crr` 0.00015, and 108 use
5.0 with 0.00232. Rolling resistance thus differs 15-fold between trains.

### Checks
Class 375, three cars: 44.2 + 35.4 + 44.2 = 123.8 t, `Cd` 5, `Crr` 0.00232, two powered cars. The
formation is inferred from the scripts (engine, coach, engine) and the blueprints. In m/s²:

| Phase | Speed (m/s) | Sum of `s` | Measured | Formula |
|---|---|---|---|---|
| Coasting forwards | 8.12 | 2.6 | -0.0290 | -0.0287 |
| Coasting forwards | 13.18 | 2.6 | -0.0382 | -0.0384 |
| Coasting in reverse | 4.47 | 1.8 | -0.0239 | -0.0240 |
| Full power forwards | 5.41 | 2.6 | 0.6505 | 0.6531 |
| Full power forwards | 9.89 | 2.6 | 0.6464 | 0.6470 |
| Full power in reverse | 2.40 | 1.8 | 0.6546 | 0.6554 |

With one full-drag end in both directions the coasting figures would be 0.0278, 0.0360 and 0.0243,
a worse match each time. The first 3 s of a full-power start are left out: the speed was still too
uneven to fit (0.605 ± 0.009 measured, 0.656 expected).

Class 156, two cars of 39.5 t, `Cd` 2.6, `Crr` 0.00015, at 8.45 m/s under light power: implied
resistance 0.50 kN, formula 0.43 kN. The margin is poor because the resistance is a small
difference between larger numbers.

Class 166, three cars, `Cd` 2.04, `Crr` 0.0006, reported mass 122.3 t, coasting where the gradient has no
effect. Here the two end cars face opposite ways, so the sum of `s` is 2.6 forwards:

| Speed (m/s) | Measured | Formula |
|---|---|---|
| 25.9 | -0.0312 | -0.0308 |
| 23.8 | -0.0265 | -0.0268 |
| 23.5 | -0.0262 | -0.0264 |

## Force to acceleration
`a = (ΣF - ΣR + ΣG) / M`, with `M` the mass of all vehicles. Every powered vehicle pushes with its own
force.

An engine's force is shared equally between the vehicle's bogies with `Powered` `eTrue`; the others get 0 (*static*).
So a vehicle with an engine but no powered bogie does not push. This matters for units that give every car the same
engine simulation: in the AP Class 317 only the MSO has powered bogies (75 kN for the unit, not 300).

`M` includes cargo, fuel among it: a vehicle's mass is its blueprint `Mass` plus its cargo, and
`GetConsistTotalMass` returns the sum (*static*). The Class 156 reported 79.9 t against 79.0 t in the blueprints. The
Class 166 reported 122.33 t against 119.24 t: three cars with a `Capacity` of 1030 (diesel fuel) each, which
adds 3.09 t, so fuel counts as 1 kg per unit (other cargo: [scenarios.md](scenarios.md), "Freight and fuel"). The mass falls as fuel is used, and the physics follows in
steps of 0.001 t (*static*).

Inside the physics, half the blueprint mass belongs to the bogies and the rest, with all the cargo, to the body
(*static*). This does not change the formula.

## Gradient
Found by static analysis; the traces confirm rules 1 and 3 except for a few per cent (see Checks).

1. Each bogie gets a force along the track: `G = g · m_b · 9.81`, in kN. It acts at the first axle.
   - `m_b`: the vehicle's blueprint `Mass` divided by its number of bogies, in tonnes. **Cargo and fuel are
     left out**, although they count in the mass that the force has to move.
   - `g`: height difference between the first two axles of the bogie, divided by the distance between them
     (the sine of the slope). Positive when it helps the vehicle forwards.
2. A whole train therefore accelerates by `9.81 · g · M_b / M`, with `M_b` the sum of the blueprint masses
   and `M` the total mass with cargo. For the Class 166: 119.24 / 122.33 = 0.975 of the full value.
   **The slope is per bogie, not per consist**: `physWheel_applyForces` reads the positions of the bogie's own axles 0 and 1
   (`g = (y1 - y0) / distance`), so each bogie of a vehicle sees the slope under itself. A consist spanning a change of
   gradient feels a different `g` on each bogie. (Confirmed in IDA, 0x180b73410.)
3. **Slopes gentler than 1 in 150 count as level**: when `|g| < 1/150`, `G` is 0.
   At 1 in 150 the full force appears at once.
4. The physics world also has ordinary gravity, 9.81 m/s² downwards. It adds no pull along the track:
   on slopes below the limit nothing is left over.

### Checks
Class 166 coasting with zero effort. "Pull" is the measured acceleration with the resistance formula taken
out; "full" is 9.81 × `GetGradient` / 100. In m/s²:

| Slope | Speed (m/s) | Pull | Full | Pull / full |
|---|---|---|---|---|
| 1 in 93, climbing | 1.7 to 8.4 | -0.1000 | -0.1055 | 0.944 to 0.949 |
| 1 in 93, rolling back | 1.3 to 4.1 | -0.1000 | -0.1055 | 0.946 to 0.949 |
| 1 in 135, climbing | 25.3 to 31.0 | -0.0675 | -0.0727 | 0.917 to 0.950 |
| 1 in 135, descending | 25.9 to 26.3 | 0.0735 | 0.0727 | 1.010 to 1.013 |
| 1 in 158, descending | 30.3 to 32.2 | -0.0001 | 0.0621 | 0.00 |
| 1 in 180, descending | 30.0 to 31.0 | 0.0000 | 0.0545 | 0.00 |
| 1 in 187, descending | 16.8 to 17.2 | -0.0003 | 0.0524 | 0.00 |
| about 1 in 200, descending | 23.5 to 23.8 | 0.0002 | 0.044 | 0.00 |
| 1 in 230, climbing | 33.0 to 33.2 | -0.0001 | -0.0427 | 0.00 |

- The limit lies between 1 in 158 (no pull) and 1 in 135 (nearly full). The exact 1 in 150 is *static*. The 1 in 185 in the manual of the AP Class 156 is wrong for the game itself:
  1 in 180 gives nothing.
- At 1 in 135, climbing and descending average 0.97, as rule 2 predicts. The difference between them
  is open: at these speeds something pushes forwards by about 0.003 m/s² on the slope, as if
  the drag were 10% lower there. On the level the drag formula fits within 0.0002 at the same speeds.
- At 1 in 93 the pull is a further 2.7% below rule 2, in both directions. Pulling force has a similar loss:
  at full power the Class 166 accelerates 2.7% less than its reported effort and mass give
  (13 to 21 m/s). The cause is open. The Class 375 shows 0.4% at most.
- An engine can use rules 1 to 3 as they are; the error was at most 0.004 m/s² here.

**Content warning**: some add-ons make up for the limit themselves. The AP Class 156 powers or brakes itself
from its script on gentle slopes (its manual says so). Don't use it to measure gradient force, and
expect it to pull wrongly in an engine that applies real gravity on every slope.

## Resting and slopes
The original has no "stopped" snap and no static friction: a train at rest is only held by brake force (which fades near
zero speed, next section) and by the 1 in 150 level limit above. A train without brakes on a slope steeper than 1 in 150
therefore rolls away; below it nothing pulls. The engine's "stopped train stays still" rule (DIFFERENCES D01, its 0.05 m/s
threshold and its holding limits) is the engine's own design, not original behaviour: IDA shows no counterpart.

## Brake force near a stop
*Static.* The brake force on an axle is limited to `0.5 · m_a · |v| · 60`: half of what would stop it in
one physics step. So brakes fade out as the train stops and cannot hold it at exactly 0.
On a slope this gives a steady creep of about `v = 9.81 · g / 30` with the brakes hard on, for example
0.007 m/s at 1 in 50. This is derived from the formulas, not observed.

## Adhesion
*Static*, limit only.

1. The limit is `μ · m · 9.81 · (1 - |g|)`, compared with the net drive or brake force at the axle.
   Only the first axle of each bogie is tested. Which mass `m` covers was not confirmed.
2. `μ` goes from `DryFriction` to a bad-weather value in proportion to precipitation density (at most 1):
   - rain: `WetFriction`;
   - sleet or hail (types 1 and 2): `WetFriction + 0.5 · SnowFriction`;
   - snow (type 3): `SnowFriction`.
3. With sand on, `μ` is multiplied by `SandFrictionMultiplier`.
4. When slipping, the force becomes 0.75 of the limit. Recovery is gradual, 1/64 per step.

Some add-ons switch this off with huge values: the Class 156 has `DryFriction` 100.

## Timing
- The physics step is fixed at 1/60 s, whatever the frame rate; several steps run in one frame if
  needed (*static*, agrees with the capture).
- The force is worked out from the speed and lever values of the previous update.
- The speed changes once per step: 59 changes per second while the script
  updated 78 times per second. Some updates therefore see the same speed twice.
- `SpeedometerMPH`, read in `Update`, matches the speed of the previous update.

## Edge cases
- **Before the first running tick**: speed, acceleration and effort are exactly 0.
- **At rest**: in about 4,400 readings over three stops, none was 0. The speed settled
  at 0.0003 to 0.002 m/s (under 0.005 mph).
  - Brakes on or off made no clear difference: after the first stop it held at -0.0012 m/s with
    the brakes on, then eased to -0.0009 m/s in the 11 s after release. It did not build up.
    The easing fits resistance rule 3, which predicts a decay time of `1 / (9.81 · Crr)` = 44 s.
  - The sign need not be the direction last travelled: it was negative after both the forward
    and the reverse run.
  - The train visibly moves: the player sees the creep from the free camera (observed by eye, 2026-12-18).
  - The gauge shows the same small value, so a script testing `speed == 0` fails at rest.
    Content must use a threshold. The Class 365 script, for example, compares with 0.1 m/s.
- **Stopping**: braking holds about -0.9 m/s² down to the last 0.03 m/s, then the speed drops to the
  resting value within about 0.1 s.
- **Just after loading**: the speed jitters (up to 0.025 m/s seen) for about 1 s while the train settles.

## IDA references
Build and address rules: CLAUDE.md, "Spec content rules".

| Rule | Function | Address | What is there |
|---|---|---|---|
| Timing | `physScene_create` | `0x180b668f0` | gravity, fixed 1/60 s step |
| Timing | `cPhysicalConsist_update` | `0x180b60c00` | fills in each axle's drive force, brake force and mass; only a bogie's first axle gets them |
| Timing | `physConsist_step` | `0x180b6dbb0` | one step: bogies first, then resistance per vehicle |
| Timing | `physBogey_update`, `physWheel_update` | `0x180b74ef0`, `0x180b74010` | the way from the bogie to each axle |
| Gradient 1, 3; Brake force near a stop | `physWheel_applyForces` | `0x180b73410` | slope, 1/150 limit, brake limit, force on the track |
| Gradient 1 | `cRailVehicle_CreateBogeys` | `0x180c09e20` | blueprint mass divided by the number of bogies |
| Gradient 1 | `cBogey_GetCarriedMass`, `cBogey_SetCarriedMass` | `0x180c519a0`, `0x180c51a20` | that mass, stored once |
| Resistance | `physCar_applyResistance` | `0x180b7c900` | drag and rolling resistance, 1 or 0.6 |
| Force to acceleration | `cEngineSimComponent::vf15_o56`, `cBogey::vf44`, `cBogey::vf23` | `0x180bce9b0`, `0x180c51900`, `0x180c51a00` | counts the powered bogies and shares the force; reads `Powered` (+228); sets a bogie's drive force (+136) |
| Adhesion | `physAdhesion_limitForce`, `physAdhesion_getMu` | `0x180b80f70`, `0x180b81160` | limit, slip and recovery; friction by weather |
| Force to acceleration | `cRailVehicle_GetTotalMass`, `cRailVehicle_GetBlueprintMass` | `0x180c0c850`, `0x180c10e00` | mass with and without cargo |
| Force to acceleration | `physVehicle_splitMass`, `physCar_refreshMass` | `0x180b79020`, `0x180b7ccb0` | split between body and bogies; update when the mass changes |
| Speedometer | `cEngineSimLocoBase::update` -> `0x180be85d0` | `0x180beb730` | runs `handleSimController` for each engine |
| Speedometer | controller dial pass | `0x180c41410` | writes the speed and accelerometer controls, then `setDialValues` |
| Speedometer | `cEngineSimDieselOrElectricBase::setDialValues` | `0x180bfccd0` | `Ammeter` from the motor current |
| Diesel traction | `cEngineSimDieselElectric::calcTractiveForce` | `0x180c01190` | `min(P/\|v\|, curve)`, 0 under 1 kW |
| Diesel traction | `cEngineSimDieselOrElectricBase::limitAndRampForce` | `0x180bfc770` | thyristor/throttle clamp, ramp by `TimeToGetToMaxForce` |
| Diesel traction | `cDieselPowerUnit::updateRpmAndPower` | `0x180bfeed0` | RPM target and unit power (thyristor branch at blueprint +156) |
| Geared/hydraulic | `cEngineSimDieselGeared::calcTractiveForce`, `cDieselGearedPowerUnit::calcGearForce`, `cDieselGearedPowerUnit::updateGearSelection` | `0x180c024f0`, `0x180c01b70`, `0x180c019b0` | gear model; shared with `cEngineSimDieselHydraulic` |
| Facing | `cRailVehicle::GetFlipped` / `SetFlipped` / `ToggleFlipped`, `cEngineSimLocoBase::getDriveDirection` | `0x180c04e40`, `0x180c04e50`, `0x180c04e60`, `0x180beeb30` | flipped byte at +0x15C; reverser sign |
| Bogie pose | `cBogey::CalculateWorldPosition` | `0x180c50b70` | returns at once for a bogie with fewer than 2 axles |

Engine blueprint fields (read via the serialization tables): `MaxPower` +0x48, `MaxForce` +0x4C, `MaxSpeed` +0x58, `HasThyristorControl` +0x9C, `CylinderPressureForBrakeToCutPower` +0xAC, `MaxContinuousForce` +0xB0, `TractiveEffortVsGearProportion` curve +0x108, `TimeToGetToMaxForce` +0x120; power unit blueprint `MaxPowerAtRail` +0x14.

Electric traction and the speed/acceleration outputs have no references yet: add them when the code is next opened.

## Open questions
- What keeps the resting speed above zero: a guess is leftover motion in the physics solver.
  A slope is unlikely on this run, as the speed did not grow with the brakes off. Gradient not recorded.
- Does the train move at the reported resting speed, and does it keep going or drift back and forth? Movement is seen but not measured.
- Is `SpeedometerMPH` the speed of the vehicle or of the consist? They differ too little here to tell.
- Gradient: what pushes a train forwards by 0.003 m/s² on slopes at 25 m/s and more, and why do slope pull and
  pulling force both come out 2.7% short on the Class 166 but not the Class 375? A second diesel would tell.
- Does the 0.6 factor hold for long trains, and for consists with all vehicles facing the same way?
- Adhesion: when slip starts and ends, and how it spreads to the other axles. No slip in any capture.
- What enables the brake power cut, and does an overload trip cut the force of an electric vehicle?
- Throttle curve, `MaxForce` limit and build-up time need a diesel-electric capture.
- Combined throttle/brake levers, diesel-mechanical, hydraulic and steam traction.
