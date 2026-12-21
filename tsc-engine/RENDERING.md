# Rendering decisions

Agreed with the user on 2026-12-19.

1. Look the same as the original first. Improvements come later, as options.
2. Target the user's own computer: Intel Iris Xe, Vulkan, 8 GB RAM. Aim for a steady
   60 fps on a busy route, and stream scenery carefully to save memory.
3. Our own renderer on `wgpu`, not Bevy.

## Defaults (proposed to the user, no objection)
- Read the original game files directly. Add a faster cached copy only if loading is slow.
- Keep positions accurate over long distances (tiles, floating origin) from day one.
- Keep drawing separate from the simulation; physics stays at 60 steps/s.
- Draw repeated objects together (instancing).
- Support material types one at a time, most used first, with a plain fallback so
  nothing is invisible.

## Order of work
1. One model (Class 166) with textures and a free camera.
2. A route: terrain, track, scenery, tile streaming. Test route: Liverpool–Manchester.
3. A train on the track, with the physics core checked against the Class 375 and 166 captures.
4. Driving: controls, Lua scripts, cab, brakes.
5. Signals, scenarios, sound, menus.
