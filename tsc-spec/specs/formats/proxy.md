# Sound control (`.proxybin`, `.proxyxml`)

Status: draft
Evidence: 594 `.proxybin` files parsed; 2 more are broken even after repair. Container: [../serz.md](../serz.md)

## Purpose
Says which [.dav](dav.md) samples play, when, how loud and at what pitch, driven by
simulation values. Every `.proxybin` ships with a `.proxyxml` holding the same data
as SERZ-style XML (without the exact-float attributes).

## Structure
`kLoud::cProxyControlLoader` → `ProxyControl` → one control object. Classes:
ambient, generic, diesel, electric, steam, weather, track, track item, UI and Lua.

| Field | Content |
|---|---|
| `ActivationDistance` | f32, distance at which the sound set wakes (m, inferred) |
| `Sound` | list of sounds |
| `Curve` | list of named (X, Y) point curves |
| `ModifierChain` | lists of volume or pitch modifiers: controller name + curve |
| `InstanceGroup` | limit on simultaneous plays and what to do beyond it |
| `Loop`, `Oneshot` | what to play and when; refer to a sound and a modifier chain |
| `Exhaust` | steam only: elements, wheel diameter, cylinders |

**Sound**: single sample, or random choice with a `Likelihood` per sample. Has
looped flag, priority 1–100, base volume and variation, base pitch and variation,
and start and end distances of attenuation.

**Loop**: plays while its controller meets `LoopCondition` (`ValueInRange`,
`ValueIsChanging`, `ValueIsChangingUp`, `ValueIsChangingDown`) within a start–end
range. **Oneshot**: fires on `TriggerType` (e.g. `ValueMovesPast`,
`EveryTriggerValueIncreasing`, `ValueIsChanging`) at `TriggerValue`.
Both have `PlayState`: `INSIDE`, `OUTSIDE` or `BOTH` (cab or exterior).

**Ambient** loops and oneshots add filters: weather (clear, overcast, rain, storm),
season, and time of day.

**Controllers** are named values: built-in ones such as `Speed`, `AbsoluteSpeed`,
`ListenerDistanceSquared`, `Curvature`, `DistanceTravelled`, `JointCount`, or an
engine control's name.

**Instance group** actions: `RejectNew`, `StopOldest`, `StopNewest`.

## Edge cases
- **Damaged files**: 207 of 594 readable files have every byte 10 expanded to 13, 10
  by a text-mode copy. Replacing each 13, 10 pair with 10 repairs them.
- 18 `.proxybin` files are empty; the `.proxyxml` twin still has the data.
- The field name `NoFutherAttenuationDist` is misspelt in the data; keep it.

## Answered (see sound.md)
- The loader reads both forms; a damaged `.proxybin` (text-mode CR LF) can be repaired by turning
  13 10 into 10 and reading again (the engine does this). Which of the pair the game prefers: not checked.
- Curve interpolation is linear with clamping at both ends; modifiers multiply (sound.md).
- `ProxyControlRevision`: `eLegacyCompatibility` rolls off at 1.5 with a far limit, `eVersion2`
  at 1.0 with none (sound.md, per-frame).
- Controllers are named per proxy; names come from the vehicle's controls (sound.md).
