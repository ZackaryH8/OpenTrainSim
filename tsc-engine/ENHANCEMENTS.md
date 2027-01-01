# Ideas for later

> [!CAUTION]
> # 🛑 STOP: DO NOT IMPLEMENT ANYTHING IN THIS FILE 🛑
>
> **This applies to everyone: people and AI assistants.**
>
> These are ideas, not tasks. None of them is approved, designed or scheduled.
>
> - **Do not** write code for them, not even groundwork, settings, switches, stubs or interfaces.
> - **Do not** restructure existing code to make room for them.
> - **Do not** copy them into `TODO.md`, `tasks/` or the specs, or open pull requests for them.
> - **Do not** take a mention of this file, or a related task, as permission.
>
> The job now is to match the original game: see [TODO.md](TODO.md).
>
> An idea may only be started when the project's owner says so for that idea by name. It then moves
> out of this file and into `TODO.md`. **If it is still written here, the answer is no.**

Everything below is a sketch and may change or be dropped.

## Classic and Enhanced

One engine and one build, with a choice in the settings.

- **Classic** is the default and matches the original. The specs describe only this.
- **Enhanced** turns on upgrades to how things look and sound, each with a switch of its own.
- Looks and sound never change how trains, signals or scripts behave. Both choices should give the same
  fingerprint from `--measure`.

## Kinds of change

| Kind | Example | How it might ship |
|---|---|---|
| Engine fix: no content can depend on the old behaviour | Crashes, memory limits, stutter | Always on |
| Behaviour fix: content may be tuned around the original | A stopped train that creeps (D01) | On, with a switch for compatibility |
| Looks and sound | Bounced lamp light | Off in Classic, a switch in Enhanced |
| New system | Better adhesion, brakes or AI dispatching | Chosen by the player or the content |

## Looks

- **Bounced lamp light.** At night the sides of trains in stations are dark, because light does not come
  back up from the platform. Either each lamp gives a soft glow from the ground below it (cheap and steady,
  but it guesses the ground's colour), or the light is gathered from the picture (SSGI: real colours,
  but only from what is on screen, and it costs more).

## New systems

- The original's model and ours side by side, behind the same interface.
- Existing trains keep the original's physics, which they were tuned for. A train can ask for a new
  system in a small extra file, which the original game should ignore.
- The choice is made when a scenario starts, and is saved with it.
- Existing Lua calls never change. New features get new calls, and scripts can ask whether they exist.

## Multiplayer

- One player hosts. The host decides the time, weather, signals, points, AI trains and the rules of the
  session. Looks are up to each player.
- Each player's own computer runs the train they drive, and sends its place, speed, lights and doors.
- Add-ons are compared on joining, and a missing train gets a substitute. Content is never sent.
- Free roam and timetables come first. Most scenario scripts expect a single player.
- Nobody pauses or skips time except the host, for everyone.

A possible order: run a session without the viewer; several driven trains in one session; driver's actions as
commands; two computers on one network; then signallers, dispatchers and coupling.

Open: a few friends, or public servers? Who runs a train once two players' trains are coupled?
