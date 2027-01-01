# Steam engine simulation

Status: draft
Related Lua API: GetTenderWaterCurrent, GetTenderWaterCapacity, AddTenderWater, GetTractiveEffort; the controls below by name
Evidence: read in IDA (static). No capture, and none planned with a steam engine; check formulas with `tools/oracle`.

## Purpose
Fire, boiler, cylinders and injectors of a steam engine: how much force the train gets, how fast coal and water go, and the smoke.
Brakes are in brakes.md, the chuff and exhaust emitters in particles.md.

## Inputs
| Input | Range | Source |
|---|---|---|
| `Regulator` `r` | value / maximum, 0…1 | control (or the throttle part of `CombinedThrottleBrake`) |
| `Reverser` `c` | value / maximum, or / minimum backwards, −1…1 | control: the cut-off |
| `FireboxDoor`, `Stoking`, `Damper`, `Blower`, `CylinderCock` | 0…1 | controls |
| `LiveInjectorSteamOnOff`, `LiveInjectorWater`, `ExhaustInjectorSteamOnOff`, `ExhaustInjectorWater` | 0…1 | controls |
| `cSteamSubSystemBlueprint` and its parts | below | engine simulation blueprint (bin-class-dictionary.md) |

Units are the blueprint's: pressure psi, water and coal lb, rates lb/h, sizes in inches, `MaxForce` 1000 lbf (physics.md). Temperature is the model's own, 300…1000;
what is shown is `(T − 300)/700 · (MaxTemp − MinTemp) + MinTemp`. `dt` in seconds. Blueprint names are in code type.

## Behaviour
State: fire temperature `T`, coal on the grate `C`, smoke held `S`, smoke colour `s`, boiler pressure `P`, boiler water `M`, priming `q`.

### Start
1. `T` = 775, `C = IdleFuelMass`, `S` = 50, `P = 0.95·MaxPressure`, `M = MaxWaterMass / MaxWaterHeightMultiple` (level 1).
   While starting up or shutting down, `C` moves between half of `IdleFuelMass` and all of it (half of it in expert mode) over `StartupTime` or `ShutdownTime`.
2. When `P` ≤ 10 or `C` ≤ 0 the `Startup` control is set to 0. The rest runs only while boiler water level > 0.02.

### Force
3. `F = 4.4482·MaxForce · E(mph) · sign(c)·K(|c|) · r^0.8 · max(0, 1.17647·P/MaxPressure − 0.17647)^1.35` in kN, held within ±4.4482·`MaxForce`.
   `E` is the curve `TractiveEffortLinearVsSpeed` at |v| × 2.25, `K` is `TractiveEffortVsCutoff`. With the cylinder cocks open × `CylinderCocksPowerEfficiency`.
4. When the cylinders' use `U` (rule 6, from the frame before) is above `ExhaustLimit`, `F` is replaced by `−min(0.0044482·MaxForce, 17.79·MaxForce·(U/ExhaustLimit − 1))`:
   in practice no force at all. (Looks like a unit slip in the original. Match it.)
5. Priming takes off `q · PrimingPowerLossProportion` of it (rule 15).

### Steam used (lb/h)
6. Cylinders: `U = min(1.4·ExhaustLimit, 572.958 · n · V/max(1, P/MaxPressure) · ((1.176·|c|)² + 0.15) · g · Effectivity)`, with `n = |v|/(2π·driving wheel radius)`,
   `V = π·(Diameter/2)²·Stroke·NumCylinders·NumStrokes/1728` ft³. Then ÷ `Superheater`, or with priming × `(1 + PrimingWaterUsageIncreaseProportion·q)` instead.
   The wheel radius is the largest of the engine's.
7. `g`, the steam the regulator lets through: simple type `r^PilotValveFullOpening`; with a second valve, below `s₂ = SecondValveStartPos` it is
   `(r/s₂)^p · p`, `p = PilotValveFullOpening`, and above `(r − s₂)/(1 − s₂)·(1 − m) + m`, `m = MainValveInitialOpening`.
8. Total `= BasicSteamUsage + U +` both injectors (rule 17) `+` open safety valves (rule 14) `+` heating `+` ejectors and compressor; × 1.15 with the cocks open.
   The electric generator adds `SteamUsageRate` and runs while `P > MinWorkingPressure`, but after the pressure was worked out, so it costs no pressure.
   With `ManuallyStoked` and `P > MinOperatingPressureForStoker`, `MinStokingRateSteamUsage·dt` is added. (The original subtracts the maximum from itself, so the lever has no say.)
9. `M` falls by `0.7 · total · dt/3600`.

### Draught and fire
10. Blast `B = min(1, U/ExhaustLimit)^BlastExponent`. If that is below the blower's `ProportionOfBlastEffect` `w`, add `(w·Blower)^EffectExponent`.
11. Temperature: aim `A = 500 + 500·Damper`; with the grate under 15 % of `MaxFuelMass` (`x` the part) × `(10.842x − 24.089x² − 0.0903)`.
    - `T < A`: rate `3.6·B·(T/A)^1.75 + 0.0167`; otherwise `B·(A − T)/T − 0.001`. Above 850, × `1 + 0.55·(T − 850)/150`.
    - `T += rate·dt`, kept in 300…1000.
12. Coal burnt `= min(GrateLimit, max(BasicCoalUsageRate, BurnRateVsSteamUsageRate(U)))` lb/h. No coal left ends the scenario (error 9).
    Stoking works with `FireboxDoor` > 0.9, and `ManuallyStoked` or `P > MinOperatingPressureForStoker`: `MinStokingRate + Stoking·(MaxStokingRate − MinStokingRate)` lb/h, up to `MaxFuelMass`,
    out of the tender (1 lb = 1/2240 ton). `f` lb of it cools the fire: `T ×= 1 − 0.85·f/C`, and `S += f·SmokePerPoundOfFuel/100`.
13. Heat `H = (C·T·(1 − e)·(1 − d)·(0.18 + 0.82·B) / (1000·IdealFuelMass))^DraftingEffect`: `e` the part of coal over ideal, `(C − ideal)/ideal` or 0;
    `d` the loss by smoke colour, `0.15 − s` up to 0.15, `0.35·s` above. So a light grey exhaust is best.
    Steam made `G = min(MaxOutput, MaxOutput·H·Effectiveness)` lb/h.

### Boiler
14. Pressure: `P += sin(P/190.9859) · (G − total)·z·Responsiveness · dt/7200`, in 0…1.2·`MaxPressure`, where for `Volume` `b`: `z` = 0.6688 under 200, 0.1 over 2000, else
    `0.8354 − 0.0001b − 3·10⁻⁷b² + 10⁻¹⁰b³`. With the fireman automatic (rule 18) it is also kept in 0.65·`MaxPressure` … `MaxPressure − 0.25`.
    Each safety valve opens above `PressureForOpen`, closes below `PressureForClose`, and uses `SteamUsage`; its control `SafetyValve1`, `2`, … follows.
15. Priming: level `l = M/MaxWaterMass · h`, `h = MaxWaterHeightMultiple`, `u = U/ExhaustLimit`. It starts at `l₀ = h − (h − MinPrimingLevel)·u·PrimingFactor` (`0.9·h` when `U` ≤ 1), at least
    `MinPrimingLevel`. If `l > l₀` and `u` > 0.012: `q = (l − l₀)/(h − l₀)`, × `PrimingReductionWithCylinderCocksOpen` with the cocks open. Otherwise 0.
    With `AutomatedCylinderCocks` the cocks are worked by this.
16. Water glass: `l + Length · gradient · GaugeHeight`. Under 0.05 ends the scenario (error 4). It is the glass that counts, so a full enough boiler can fail on a steep hill.

### Injectors
17. Live and exhaust, each with its own `cSteamInjectorBlueprint`. `i` is its water control. It works when `M ≤ MaxWaterMass`, its steam control > 0.5,
    `MinInjectorProportion ≤ i ≤ MaxInjectorProportion`, `P > MinBoilerPressure` and `q < PrimingFailureLevel`.
    - Feed `W = P^0.2446592 / 3.5626502 · FeedRateMulitplier · size table · (i − min)/(max − min)`, `W/360·dt` lb from the tender (0.12 gallon a lb) to the boiler.
      Table for `Size` 4…15: 487.3, 702.2, 944.5, 1222.2, 1530, 1773.2, 2295, 2754, 3580, 3133.4, 4207, 4819.5 (under 4: 0; over 15: as 15).
    - Steam `= 0.65 · (lb fed this frame)·3600 / (44.6·P^−0.64188212) · SteamUsageMultiplier`; the exhaust injector × 0.85.
    - Not working with water on: `0.7·i·dt` gallons run to waste.
    - An empty tender ends the scenario: error 4 for water, 3 for coal.

### The fireman
18. He is automatic for every engine the player does not drive, and for the player's unless it is in expert mode with the automatic fireman option off, or he is switched off.
    He sets the same controls the player has:
    - **Fire.** Shovels while `C < IdealFuelMass`, but not when `C` is over 0.9 of it with `T` < 850 and `C/ideal > T/1000`. Door 1; `Stoking` 1, or when what is missing would take under 60 s at the full
      rate, `max(1 − C/ideal, 0.4, 1.25·burning rate/MaxStokingRate)`. He goes on for 60 s after the last time he had to. Then both 0.
    - **Water.** Starts when the level `l` × (1 + gradient, downhill only) is under 0.7 and stops when `l` is over 0.9 × that factor. Exhaust injector on full; the live one too while
      0.7 × total steam use is at least what the exhaust injector is feeding (its field +0x1B0 ÷ 0.12). Then all off.
    - **Blower.** With `B` < 0.025: `½·(0.1 + 0.2·min(1, 0.35·C/ideal + 0.2·T/1000 + 0.1125·smoke rate))`, otherwise 0. In the blowback case (a flag from the caller): blower 1, `Stoking` and door 0.

### Smoke and blowback
19. Smoke rate `= min(MaxSmokeRate, S, (0.2 + 0.8·B + T/1000)·min(1, 7·S/(SmokePerPoundOfFuel·MaxFuelMass/100)))`; `S` falls by it each second.
    Colour: `y = min(rate, 1.5)/1.5`, `y −= 0.65·y·(0.55·B + 0.4·FireboxDoor)`, `s = min(1, y^1.6)`.
20. Blowback, only with `TestForBlowback`, the fireman not automatic and the door ≥ 0.05. `k = min(1, 0.35·C/MaxFuelMass + 0.2·T/1000 + 0.1125·smoke rate)`, blower needed `n = 0.1 + 0.2k`.
    - In the open: `0.65·max(k·(n − Blower)/n, 1 − B/0.025)` when `B` ≤ 0.025 and `Blower` ≤ `n`, otherwise 0.
    - In a tunnel: `0.7·(1 + k)` for the first 3.5 s, then `0.4 + 0.6k − 0.5·k·(n − Blower)/n`.
    - Over 0.8 for more than 3 s ends the scenario (error 5).

### Steam chest gauge
21. `P` when `U ≥ ExhaustLimit`, otherwise `min(P, P·U/ExhaustLimit · j)`: `j = 1 + 2.5·(c − 0.01)/0.99` forwards, `|1 + (c + 0.01)/0.99|` backwards, with |c| at least 0.01.

## Timing
Order in one step: force (3), blast and overload (10, 4), temperature, burning, steam made from the **last** step's heat, stoking, heat, priming, steam used, pressure, blowback, generator, glass, chest.

## Edge cases
- Rule 20 in the open can reach only 0.65, so it never ends a scenario there: blowback kills only in tunnels.
- `CutoffSteamUsageScaler`, `SpeedSteamUsageScaler` and `TotalSteamUsageScaler` are not used in the functions read.

## IDA references
| Rule | Function | Address |
|---|---|---|
| all | `cEngineSimSteam::update` (most parts inlined here) | 0x180BF3540 |
| 1 | `cSteamFirebox::init`, `cSteamBoiler::init`, `cEngineSimSteam::updateStartupProcess` | 0x180BF09E0, 0x180BF1D60, 0x180BF6160 |
| 3 | `cEngineSimSteam::CalculateTractiveEffort` | 0x180BF5070 |
| 4, 10 | `cEngineSimSteam::UpdateBlast` | 0x180BF5710 |
| 6–9, 14 (valves) | `cEngineSimSteam::UpdateSteamUsage` | 0x180BF5890 |
| 12, 13 | `cSteamFirebox::BurnFuel`, `::Stoke`, `::UpdateEnergyOutput` | 0x180BF0E60, 0x180BF0F60, 0x180BF1160 |
| 13–16 | `cSteamBoiler::UpdateGeneration`, `::UpdatePressure`, `::UpdatePriming`, `::UpdateWaterLevel` | 0x180BF1E00, 0x180BF2180, 0x180BF1F60, 0x180BF2370 |
| 17 | `cInjector::Update`; size table | 0x180BF2900; 0x18129D940 |
| 18 | `cEngineSimSteam::IsFiremanAutomatic`; `cAutoFireman::UpdateFire`, `::UpdateInjectors`, `::UpdateBlower` | 0x180BF6850; 0x180C4BDF0, 0x180C4C2C0, 0x180C4C750 |
| 19, 20 | `cSteamFirebox::UpdateSmoke`, `::UpdateBlowback` | 0x180BF15C0, 0x180BF12C0 |
| 21 | `cSteamCylinder::UpdateChestPressure` | 0x180BF2750 |
| | `cEngineSimSteam::DrawDebug`: the game's own read-out of all this, by a flag at +0x90 | 0x180BF4860 |

Engine fields: pressure +0xF8, glass +0xFC, boiler water +0x100, steam made +0x104, priming +0x108, `U` +0x120, chest +0x124, blast +0x150, total use +0x154, smoke rate +0x160;
firebox at +0xA0: temperature +0x20, coal +0x28, smoke +0x2C, colour +0x30, heat +0x34.

## Open questions
- Steam heating (`cEngineSimSteamHeating::Update` 0x180C4CE50), ejectors and compressor (`cSteamCompressorEjector` 0x180C4B950, `UpdateVacuum` 0x180C4B640) are found but not written down. Steam brake force: 0x180BFB620.
- Simple and intermediate control modes for steam (`StopgoRemapper`, `IntermediateRemapper`), how AI drives one (`vf17` 0x180BF6540), and water troughs (`WaterScoopRaiseLower`).
- Who tells the fireman of a blowback, and which option is number 6 in rule 18.
- Whether rule 4 is seen in play: run `update` in the oracle, or read the values from the running game.
