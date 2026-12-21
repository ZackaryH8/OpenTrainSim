# Game architecture (plugins, singletons, vtables)

Status: stub
Related Lua API: none
Evidence: static analysis in IDA only (2026-12-19).

## Purpose
How the game is put together, so that later reading of the track, consist and AI code can find the
concrete class behind an interface call.

## Behaviour
1. `RailWorks64.exe` (386 KB) is only a host. It loads `plugins/GameManagerVC64.dll`
   (`GameManagerDX12_VC64.dll` for the DX12 build). All game code is in that one DLL.
2. The DLL is built from separate "plugins" (Engine, ParticleManager, SkyDome, TrafficManager,
   PlatformManager, Network and others) that are linked together. Each has an initialiser that registers
   its managers with `cSingletonManager`. The names `…PluginSingletonInitialise` and
   `…PluginFactoryInitialise` say which plugin.
3. A manager is registered with a creation routine (`new` plus constructor) or with an existing
   instance. Callers look it up by interface (`iWeatherController`, `Network::iManager`,
   `Network::iDispatcher` …), so most calls in the game go through an abstract `i…` class and a vtable.
4. The Engine plugin's 25 singletons are mostly rendering: 2D and 3D renderers, viewport manager,
   sky, decals, flora, heat haze, tunnel renderer, debug and font renderers, area populator, weather
   controller. Simulation managers are in other plugins.
5. Every class with virtual functions has MSVC RTTI. From a class name, the complete object locator
   `??_R4<Class>@@6B@` leads to the vtable (the qword after the locator reference).

## IDA references
| Rule | Function | Address | What is there |
|---|---|---|---|
| 2 | `cSingletonManager::Register` | 0x1806D93E0 | Registers a manager by interface; 26 callers, one per plugin. |
| 2 | `cSingletonManager::AddEntry` | 0x1806DA5D0 | Adds an entry to the manager list. |
| 4 | `EnginePluginSingletonInitialise` | 0x1808CD950 | The Engine plugin's 25 registrations. |
| 2 | `NetworkPluginSingletonInitialise` | 0x180A7F090 | `Network::iManager`, `cNetworkFactory`, `cTrackNetworkPropertyFactory`. |
| 2 | (unnamed) | 0x180C6A5F0 | Registers `cScenarioActionFactory` (scenario plugin). |
| 2 | (unnamed) | 0x18115CC30, 0x18118B6B0 | Each registers `Network::iDispatcher`; probably the two dispatcher versions. |

## Open questions
- Which unnamed initialisers belong to which plugin (consist, scripts, controls, physics)?
- The interface "id" globals hold -1 at rest, so ids are assigned at run time. How are they looked up?

## Virtual function naming in the IDB (2026-12-20)
All 3,302 RTTI vtables were walked (class from the complete object locator, bases from the class
hierarchy descriptor). Every still-unnamed (`sub_…`) virtual function got a name from the vtable that
owns it, the most-base class that uses the function (functions shared by unrelated classes, folded
identical code, were left alone, as were function-local classes):
- `Class::vf<N>`: slot N (index, byte offset is 8·N) of the class's own vtable.
- `Class::vf<N>_o<off>`: override reached only through a secondary base's vtable at this-offset `off`.
- `Class::vf<N>_thunk_o<off>`: the adjustor thunk (`this -= off; jmp`) for the same.
- `Class::scalar_deleting_dtor` and `Class::~Class`: slot 0 that tests the delete flag and frees, and the
  destructor body it calls first (310 and 72 found; the other slot-0 functions are plain `vf0`).
About 14,500 functions were renamed. When you learn what a `vfN` does, give it its real name.
