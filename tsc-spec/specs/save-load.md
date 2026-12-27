# Saved games

Status: draft (static analysis; one real `CurrentSave` and the six installed `StartingSave.bin` read)
Related Lua API: [OnSave](lua-api/OnSave.md), [OnResume](lua-api/OnResume.md),
[OnControlModeChange](lua-api/OnControlModeChange.md)
Evidence: IDA (2026-12-26 and 2026-12-27); files opened with `serz dump`.

## Purpose
A drive can be saved and gone on with later. Some scenarios start from such a save, with the train already moving.

## Files
In the scenario's folder, as `.bin` or `.xml` (`.bin` wins).

| Kind | File | Holds |
|---|---|---|
| 0 | `InitialSave` | the states of junctions, turntables and traversers |
| 1 | `CurrentSave` | the saved game |
| 3 | `StartingSave` | the player's train for a rolling start |

`CurrentSave` holds, in this order: a header (game version, `CodeVersion` 4, route and scenario versions, dispatcher `V1`,
checksums of the track and the engine simulation, `PractiseMode`); the camera's place; the player's options; the scenario
(clock, conditions, deferred events, message events); statistics; the error monitor; junctions; the trains; the time of
day; the camera; in a career the score; recorded messages.

For each train: its vehicles (number, facing, places on the track, speed, AWS state); per vehicle the brakes, the controls, the
cab, the engine simulation and power unit; the cargo levels; its driver with every instruction and target; and its path.

Messages on the screen are not saved. The game only keeps which event a message raises when it is closed, so a scenario that
waits for that never goes on after loading.

## Saving
1. For each train, `OnSave()` runs in every vehicle's script before anything of that train is written. The scenario's script
   and the signals' are not told.

## Going on
2. All scripts are loaded again and run `Initialise`, as at a new start.
3. For each train: its place and speed, then the controls, simulation, cargo and driver. Then `OnResume()` runs in each of its
   vehicles' scripts.
4. **Controls** are put back in the order the vehicle has them. After each one its scripts hear `OnControlValueChange` at once,
   if it has a cab element of a lever kind ([controls.md](controls.md) rule 3a) and is at rest. What a script does to a
   control that comes later is lost when that one is put back. A control that was moving goes on moving. `Horn` is
   then set to 0 without a word.
5. **Signals**: only those whose blueprint `ControlMode` is not 0 save their mode. When it is loaded the signal is reset, its
   present mode set to 0 and its script told `OnControlModeChange(saved mode)`. As nothing changes the present mode in
   play, the saved one is always 0.
6. The scenario script's `OnResume()` comes last, when the drive begins. It should return one value; false or nothing is
   logged as an error and changes nothing.
7. If the save cannot be read the game goes back to its first screen.

## Rolling starts
8. With `HasRollingStart` in `ScenarioProperties`, `StartingSave` is loaded after `InitialSave` on a new start. It holds the
   player's train as in a saved game, and replaces the one in `Scenario.bin`. A vehicle's `Speed` there is along the way that
   vehicle faces, so it is negative for one that is turned round in a train going forwards.
9. The vehicles' scripts hear their controls and `OnResume()` as in rules 3 and 4; the scenario's script does not.
10. Five installed scenarios have it. Three start at about 18 m/s, two and an unused sixth file standing.

## IDA references

| Rule | Function | Address |
|---|---|---|
| Files | `Scenario::SaveGame`, `LoadGame` | 0x180D6A9A0, 0x180D6B460 |
| | `WriteSave`, `ReadSave` | 0x180D6AF70, 0x180D6BD10 |
| | `SerializeCurrentSave`, `SerializeStartingSave` | 0x180D702D0, 0x180D70D30 |
| 1, 3, 9 | `cConsist::SerializeIO` | 0x180C18800 |
| 4 | `cControlContainer::SerializeIO` | 0x180BAB0C0 |
| 5 | `cSignalComponent::SetInitialControlMode` | 0x180AE5C00 |
| 6 | `cScenarioManager::OnGameStarting` | 0x180C95AE0 |
| 7 | `cScreenLoad::update` (modes: 1, 2, 3, 9 new; 4 go on; 5, 6 editor) | 0x180DDDA10 |
| 8 | `cScenarioProperties::HasRollingStart` | 0x180CF9500 |
| Messages | `cScenarioProperties::FindMessageEvent`, `RemoveMessageEvent` | 0x180CF2BD0, 0x180CF2B10 |

## Open questions
- None that the engine waits for. The engine writes a file of its own and does not read `CurrentSave`.
