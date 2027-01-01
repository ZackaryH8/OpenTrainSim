# Particle emitters (smoke, exhaust, steam, sanding, chimneys)

Status: complete (static)
Related Lua API: SetEmitterActive, SetEmitterRate, SetEmitterColour, RestartEmitter, SetInitialVelocityMultiplier and their getters
Evidence: read in IDA (static); the game's own shader sources in `dev/Shaders/TrainParticle*.fx`. Not compared with a picture of the running game.

## Purpose
Puffs that are blown along by the wind: engine exhaust, whistle and cylinder steam, sanders, chimneys, fires. An emitter is a
child entity (`cEmitterBlueprint`) of a vehicle or a piece of scenery.

## Inputs
| Input | Units | Source |
|---|---|---|
| `cEmitterComponentBlueprint` (bin-class-dictionary.md) | below | the emitter's blueprint |
| Wind speed `W`, direction `D` | m/s, rad | the weather (environment.md); SilverLining's where it is active |
| Particle quality 0, 1, 2 | | option 23, `DetailParticles` (menus.md) |
| `Startup`, `FireboxDoor` controls | | the engine, rules 18 and 22 |
| Distance to the next chuff | m | the engine's steam sounds, rule 21 |

## Behaviour

### Setting up
1. An emitter keeps an array of `_iMaxParticles`: all of them at quality 2, half at 1, a third at 0 (whole division).
   `_iParticlesToRelease` is divided the same way, but only the number a restart puts back: the first run uses it undivided.
   Both are worked out when the emitter is made, so a change of the setting does not reach those already there. The distances of rules 6 and 14 do change at once.
2. `_fEmissionRate` is the time in **seconds between releases**, so a smaller number gives more smoke. Exactly 0 in the blueprint
   becomes 0.0001. `_fFinalSize` of −1 (also when left out) means the same as `_fSize`. An empty `ShaderName` means `TrainParticleDefault`.
   `BoundingRadius` is 100 when left out. An emitter starts active, with the tint 1, 1, 1, 1 and the clock of rule 9 at `_fTimeBeforeRestart`.
3. `_vInitVelocity` is turned by the emitter's own rotation. `_vGravity` is not: it is in world axes.

### Wind
4. Every emitter gets its own gusty wind. `t` is the time driven in seconds, plus 0.06543 for each emitter before and including it in the list
   (from far to near, as last drawn):
   - speed `s = W + 0.6432·sin(0.03265 t) + 0.342·sin(5.981 t) + 0.0742·sin(10.3219 t) + 0.4742·sin(1.7543 t)`
   - direction `d = D + 0.1·sin(0.8765 t) + 0.026·sin(7.987 t)`
   - wind `= _fResistanceFactor · s · (sin d, 0, cos d)`

### Releasing
5. Nothing happens to an emitter (no movement either) after a frame in which it was off screen by its `BoundingRadius` (0: never culled).
   - Only emitters whose outermost parent never moves are culled: scenery without animated parts. Those of rail vehicles always work.
   - Each draw that is not culled wakes the emitter again, also one that rule 9 stopped: its particles go on, but its rate is 0, so it releases nothing.
   - An emitter in scenery works only while the scenery detail option (29, `DetailObjectLOD`) is at least its parent's `DetailLevel`, or that is 0.
6. With `d` the distance to the camera and reach `R` = 400, 800, 1000 m for quality 0, 1, 2, the release factor is
   `k = min(1, (R − d)·c)`, `c` = 0.005, 0.0025, 0.002. When `k < 0` and the emitter is active it stands still: no movement, no clock.
7. When more than `rate` seconds have gone by since the last release, `floor(elapsed / rate · remaining · k)` particles start, where
   `remaining` begins as `_iParticlesToRelease`. The fraction is carried over. None start when the array is full. The place that comes next is
   always kept free, so an emitter of at most one particle never gives any.
8. A rate of exactly 0 (only a script can set it) releases nothing. The clock of rule 7 then does not move on, so
   raising the rate again lets out the whole backlog at once. An emitter switched off does move its clock on, and does not.
9. With `_iParticleEmissionRollOffRate` above 0, `remaining` falls by that much every frame while it is not 0, and a clock counts down. At 0:
   with `_bRestartEmitting` the clock is set to `_fTimeBeforeRestart` and `remaining` is put back; without it the rate becomes 0 and the emitter stops, until the next draw (rule 5). Stopping is not the same as being
   switched off: `SetEmitterActive` has a flag of its own, which this leaves alone.
10. A new particle:
    - size `_fSize` ± 10 %, life `_fLifeCycle` ± 10 %, spin anywhere in ± `_fSpin` rad/s (all even chances);
    - velocity: the turned initial velocity × the script's multiplier + the velocity of the rail vehicle it is on + `_fVelocityVariance` in a random direction;
    - place: the emitter's, moved in x and z by `rand mod n − n/2` whole metres, `n` the whole part of `_v2Spread` X and Y.
      So a spread of 1 does nothing, and 2 gives −1 or 0;
    - the tint of `SetEmitterColour` at that moment. Changing it later leaves particles already out as they are.

### Moving
11. Each frame: `p += v·dt`, then `v += (wind + _vGravity − v)·dt`. So `_vGravity` is a speed that the particle settles to
    (upwards for smoke), not an acceleration, and the time constant is always 1 s.
12. A particle ends when its age reaches its life.
13. Particles stay where they are in the world when the emitter moves. When the camera has gone more than 8 tiles between two updates of an emitter
    (a jump, or a long time out of use), its particles vanish. Their places in the array are not given back.
14. `ActivateEntity(false)` takes the emitter out of the list: its particles are neither moved nor drawn, and go on from there when it is switched on again.

### Drawing
15. A square facing the camera, with the size as **half** its side, turned by spin × age. Size goes in a straight line from its own to `_fFinalSize`.
    - `_bSwitchColor`: with `a` = age / life and `m = _fPercSwitchToMidColor`, initial to mid colour over `a` = 0…m, then mid to final over m…1.
      Without it: always the initial colour.
    - Colour × tint; alpha × `min(1, (R − d)·c)` with `c` = 0.01, 0.005, 0.005. A particle with no alpha is skipped.
16. The picture is a grid of `_iRowColumnSize` squared. `_fFrameSwitchTime` 0: always the first cell. Otherwise it starts in the first and goes to the
    next (`_bRandomizeTexture`: to any) each time that many seconds have gone by.
17. Particles are drawn onto the finished picture, after every post effect and the antialiasing, and before the HUD. Emitters go from far to near; depth is
    tested but not written, and both sides show. Inside one emitter the newest slot comes first and it goes down and round the array; particles are not sorted.

    Shaders, all with fog `f = 1 − exp(−density · distance)` and with alpha × `smoothstep(0, 1, scene depth − own depth)` over 1 m, so that puffs do not cut into things:

    | `ShaderName` | Colour | Blend (source, destination) |
    |---|---|---|
    | `TrainParticleDefault` | texture × colour × global light colour, faded to the fog colour by `f` | alpha, 1 − alpha |
    | `TrainParticleEmissive` | texture × colour, no light and no fog colour; alpha × (1 − `f`); nothing at alpha ≤ 1/255 | 1, 1 − alpha |
    | `TrainParticleLit` | as default, but lit by ambient + sun × (½·n·l + ½)² | alpha, 1 − alpha |

    - Emissive does not multiply its colour by alpha, so a texture that is white where it is clear gives solid white squares.
    - For Lit, `n` is the corner's offset `o` in the camera's plane, as `(o·right, o·up, o·forward)` with the camera's axes in the world: it takes an offset that
      is already in camera space for one in world space, so the lit side swings round as the camera turns.
    - Without TSX no shader is used, whatever the name: texture × colour × the mean of the three parts of the global light colour (× 4 with `_bIntense`), linear fog
      between the fog's start and end, blended by alpha, nothing at alpha ≤ 1/255, and no soft edges.

### Engines
18. Only an engine (`cEngineBlueprint`) of a train **with a driver** works its emitters:
    - When such an engine is made without a driver, all emitters directly in it are switched off, also script-driven ones.
    - With a driver, each frame, unless `DisabledEngine`, `ScriptDrivenParticles` or a missing `Startup` control forbids it: all emitters directly in it are
      switched on when `Startup` is above 0 and off when it is not, each time that differs from the time before. It starts from "off", while emitters start active, so
      an engine that begins with `Startup` at 0 keeps its emitters on until the first change. `Startup` gets the target 1 when the engine is made with a driver.
    - Without a driver or with `DisabledEngine`, `Startup` is set to 0 each frame and the emitters are left as they are.
19. Nothing in the engine changes the rate or colour of a diesel's exhaust with its power. That is done by the vehicle's script or not at all.
20. The emitter child named **`Main Smoke Stack`** puffs with the wheels while the engine has a driver and the rate is at most 10:
    - rate 0.01 s and on; at 0.1 to 14 m/s (both ways) off, unless in a puff.
    - In a puff: on, with a rate of `min(0.02 / |v|, 0.004)`. That is the case while `T` > 0 and `(T·|v|) mod 1.4363362 < 0.47877872`.
    - `T` is the clock of rule 9, in seconds, and also falls by the frame's time here.
21. The steam sounds start each puff. At a chuff `T` is set to `0.47877872 / |v|` + the time until the chuff is heard, so the stack is on for the 0.479 m after it.
    - A chuff comes each `π · DriveWheelDiameter / (2 · NumberOfCylinders)` metres, both from the steam control in the sound proxy (1.8288 m and 2 when left out, which gives 1.4363 m).
    - Sounds run only near the camera (`ActivationDistance`). Further away there are no chuffs, so the stack is off between 0.1 and 14 m/s.
22. The child light `FireboxLight` is on while the `FireboxDoor` control is above 0, on an engine that was made with a driver.

## Timing
Once a frame with the frame's time; time is 0 while the game is not running, so particles hang still when paused. Wind runs on the same clock.

## Edge cases
- `_bIsMesh`, `_fParticleTemp`, `_fParticleMass` and `_vSpinAxis` are read and never used. `_bIntense` counts only without TSX.
- No installed blueprint names a shader: all 62 use the default. No installed vehicle has a `Startup` control (searched for by name in the loose `.bin` files).

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 1, 2 | `cEmitterComponent::preSetup`, `::ReadBlueprint`; `cEmitter::Setup` | 0x180B50630, 0x180B50B60; 0x180B56210 | copying, quality |
| 1 | `cGraphicsEngine::SetParticleDetail`, `::GetParticleDetail` | 0x180907FA0, 0x1808D0DD0 | the option |
| 3, 10 | `cEmitterComponent::UpdateInitialVelocity` | 0x180B50F10 | on move and by script |
| 4 | `cParticleManagerSingleton::UpdateEmitters` | 0x180B52AD0 | wind, states in which time runs |
| 5, 14 | `cEmitterComponent::Activate` | 0x180B50270 | who is culled; joining the list |
| 5–9, 11–13 | `cEmitter::Update` | 0x180B54A90 | |
| 10 | `cEmitter::SpawnParticle` | 0x180B56460 | particle record is 64 bytes |
| 14 | `cEmitter::CreateDeviceObjects`, `::ReleaseDeviceObjects` | 0x180B55410, 0x180B55E90 | |
| 15, 16 | `cEmitter::DrawQuadsAnimated`, `::DrawQuadsStill` | 0x180B56700, 0x180B57140 | |
| 5, 15 | `cEmitter::Draw` | 0x180B55160 | culling, fade |
| 17 | `DispatchRenderStages` | 0x1805DD060 | particles are stage 6, order 925; the HUD is stage 6, order 1100 |
| 17 | `cParticleManagerSingleton::DrawEmitters`, `::SortEmitters` | 0x180B52F80, 0x180B534C0 | |
| 17 | `cEmitter::SetShaderConstants`, `::DrawFixedFunction` | 0x180B588E0, 0x180B57AE0 | with and without TSX |
| 18, 20, 22 | `cEngine::preSetup_o24`, `::Activate_o24`, `::EnableEmitters`, `::Update` | 0x180BC8880, 0x180BC8CA0, 0x180BCB040, 0x180BC9130 | flag +0x3F9 is `ScriptDrivenParticles` |
| 20 | `cEngine::UpdateSmokeStackChuff` | 0x180BCA150 | |
| 21 | `cSteamAudioControl::updateChuffs`; `cSoundManager::SetNextChuff`, `::GetNextChuff` | 0x180D28EE0; 0x180D20360, 0x180D20260 | |

## Open questions
None.
