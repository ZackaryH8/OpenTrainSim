# Lights: lamps, headlights and glare

Status: draft (blueprint fields read from the installed files; drawing is the engine's own, see the open questions)
Related Lua API: [Activate](lua-api/Activate.md), [SetColour](lua-api/SetColour.md), [GetColour](lua-api/GetColour.md),
[SetRange](lua-api/SetRange.md), [GetRange](lua-api/GetRange.md), [SetUmbraAngle](lua-api/SetUmbraAngle.md),
[GetUmbraAngle](lua-api/GetUmbraAngle.md), [SetPenumbraAngle](lua-api/SetPenumbraAngle.md), [GetPenumbraAngle](lua-api/GetPenumbraAngle.md)
Evidence: blueprints in the core set (`Kuju/RailSimulatorCore/Lights`) and the packs' `Blueprints.pak`, dumped with
`cargo run -p world --example dump`; `cargo run -rp assets --example find_blueprints` lists which blueprints hold a class.

## Purpose
Everything that lights a night scene besides the sun and moon ([environment.md](environment.md)): station and street lamps
and the city's fill lights in the scenery, and the headlights, tail lights and cab lamps of vehicles, whose scripts switch
them. A headlight also draws a glare that is seen from in front.

## Blueprints
A light is a blueprint of class `cPointLightBlueprint`, `cSpotLightBlueprint` or `cHeadLightBlueprint`. Each has an
editor-only render component (the marker model, never drawn in a scene) and a `LightComponent` holding:

| Class | Fields |
|---|---|
| `cPointLightComponentBlueprint` | `Radius` m; `Colour` (`cHcColour`: `Red`, `Green`, `Blue`, `Alpha` unused); `CastShadow`; `DayNightCycle`; `AnimTexture`; `ProjectedTexture` |
| `cSpotLightComponentBlueprint` | as above, and `Phi`, `Theta` (degrees: outer and inner cone) |

A `cHeadLightBlueprint` is a spot light with a `HeadLightFlareComponent` (`cHeadLightFlareComponentBlueprint`):
`FlareTextureID` (the glow), `FlareSizeX/Y` m, `FlareStartSizeX/Y` m, `FadeStartDistance`, `FadeEndDistance` m,
`LensFlareTextureID` with `NumFlareTextures` pictures side by side, `LensFlareIntensity`, `ExtrusionOffset` m and a list
`LensFlare` of `ImageIndex`, `LensScaleX/Y`, `LensOffset`. Texture ids are relative to `Assets`, with `[00]` in front of the
file name.

Lights are children (`cEntityContainerBlueprint`, `ChildName` plus a matrix) of the vehicle or scenery blueprint that
holds them, nested to any depth. The light shines along its own +Z; the vehicle headlights seen have the identity rotation
and stand at the front end (z ≈ +10 m of a 20 m car).

## Behaviour
1. **Scenery lights** are on from the entity's blueprint. If `DayNightCycle` is true the light follows a boolean night flag
   of the time of day (see Night flag); otherwise it is always on. City lighting is made of such lights:
   `pointlight_100mdiffuse` (radius 100 m, grey 0.63) placed by the hundred, and small street, platform and strip lights.
   **A placed light's own values win**: when the entity's `cPointLightComponent` / `cSpotLightComponent` in the scenery
   tile has `Saved` = 1, its `Radius`, `Colour`, `CastShadow` (and a spot's `Phi`, `Theta`) are used, and the blueprint's
   are copied in only when `Saved` = 0. Routes rely on this: on route 00000001 most `pointlight_100mdiffuse` are saved as
   100 m at (0.49, 0.49, 0.25), and those along the platforms as 20 m. Only the entity's own light is saved this way, not
   lights in its children.
2. **Vehicle lights** are on after a script calls `<child>:Activate(1)` (off with 0). Colour, range and angles are those of
   the blueprint until a script sets them (`SetColour`, `SetRange`, `SetUmbraAngle` = `Phi` = outer, `SetPenumbraAngle` =
   `Theta` = inner). `Phi` and `Theta` are **half-angles in degrees**: the cone's cosines are `cos(Phi°)` and `cos(Theta°)`.
   A script's name for a light is the `ChildName` of the child that holds it.
3. **Lighting a surface** (the original draws each light as a sphere or cone into a deferred buffer, added to the lit
   result): `attenuation = saturate(1 − (distance/range)²)` for point and spot lights alike; `intensity = saturate(N·L)`;
   a spot light also scales by `smoothstep(cosOuter, cosInner, dot(−L, axis))`. Diffuse is `colour · intensity`, and the
   surface colour times it is scaled by the attenuation. Specular, when the material has an exponent: `power ·
   pow(saturate(N·H), exponent) · saturate(16 · intensity) · colour`, times the attenuation (not yet drawn). The
   shaders have no cap on the total. Specular is drawn per lamp, on materials with an exponent, scaled by the
   highlight mask. **No lamp limit**: the light manager (`cLightManager::vf39` 0x18095DC30) takes every light with a
   radius above 0 whose volume is in the view frustum; the only distance test is for shadow casters. Ours keeps the nearest
   256 of those in view, since the forward renderer loops over them (ASSUMPTION Q94).
4. **Night flag**: a hard switch. Night is when the clock lies in the arc from time-of-day colour entry 5's time up to entry
   1's time (default sky: 19:00 to 06:00). No fade.
5. **Glare** (`cHeadLightFlareComponent`): drawn only within `FadeEndDistance` of the viewer and in front of the camera.
   `fade = clamp((d − FadeStart)/(FadeEnd − FadeStart), 0, 1)`; `facing = max(0, dot(axis, towards viewer))`, used
   linearly. The quad is moved `ExtrusionOffset` m towards the viewer. Its width and height in metres (the quad is ±0.5)
   are `Start + (Size − Start) · fade` for X and Y alike; its colour is the light's colour times the texture times
   `facing` (`FLAREBLEND`, no distance fade, so it is drawn at full strength up to `FadeEnd` and then not at all).
   Lens ghosts: the light's clip position `ndc`, each ghost centred at `ndc · LensOffset`, half a screen fraction
   `ScaleX · height/width · 0.5` by `ScaleY · 0.5`, picture `ImageIndex` of `NumFlareTextures` side by side, strength
   `facing · LensFlareIntensity · (1 − fade)`. The glare is hidden by nearer things by the depth test.
6. **AnimTexture**: each update the colour of the light is the pixel `int(time · 32) mod (w · h)` of the picture (R, G, B
   from the bytes; four bytes a pixel), replacing the blueprint's and a script's colour. `time` is the game's clock.

## Timing
Per frame: lamps follow their vehicles and the clock. Scripts' calls take effect on the next frame.

## Edge cases
- A radius of 0 (some tail light blueprints) lights nothing.
- A light whose blueprint cannot be read, or whose flare textures are missing, is left out or drawn without glare.
- A blueprint that holds itself is not followed (depth 8).

## Checked and found plain
The colour, `Radius` and angles of a blueprint reach the shader unscaled (component → `AddPointLight` / `AddSpotLight` →
instance data → `DeferredPoint.fx`); the G-buffer albedo is the texture colour; the ambient pass is `albedo · AmbientLightColour`;
the final colour-processing pass has only the player's Saturation / Brightness / Contrast sliders. `cColour` alpha (0 in
`pointlight_100mdiffuse`) is not used by the light. An `AnimTexture` pixel's alpha multiplies the colour's alpha only.
A forward-mode game (graphics option 46, "Deferred Mode", off) has no scenery or vehicle point and spot lights at all: its
scenery shaders take the three directional lights only. `cOcclusionVolume` entities darken the light inside them
(`DeferredOcclusionVolume.fx`); they are not drawn (none in route `00000001-…`).

## Not drawn
`ProjectedTexture` (a picture projected by the cone: the shader multiplies the light by it, through `LightProj`),
`CastShadow` (shadow maps for the lights that set it, such as `headlight14_shadcast`),
`cSceneryRenderBlueprint::ProjectedLight` and `ProjectedLightElement` (a texture projected onto scenery), the back fill and
up light (environment.md rule 8). None of the 25 light blueprints sampled across the core and add-on packs names a
`ProjectedTexture` or `AnimTexture`, so the first and the table of colours are rarely met; shadows are the difference
you can see.

## IDA references
| What | Where |
|---|---|
| Blueprint to light (radius, colour, `cos(Phi)`, `cos(Theta)`, cast shadow) | `sub_1809C0AC0` (0x1809C0AC0) |
| Spot / point light draw (cone, sphere volumes) | `cLightManager::cSpotLight::vf23` 0x18095A290, `cLightManager::cPointLight::vf23` 0x1809573C0 |
| Shaders (sources shipped) | `RailWorks/dev/Shaders/DeferredPoint.fx`, `DeferredSpot.fx`, `DeferredFns.fxh`, `HeadLightFlare.fx` |
| Night flag | read by `cTimeOfDay::IsNight` 0x18060F960; written every frame by `cTimeOfDay::Update` 0x18060C270 (and once, from time 0, by the loader 0x18060C450 when no sky blueprint is found); entries `cTimeOfDay::GetEntry` 0x18060F940 = +0x58 + 192·n, time at +8 |
| Light component on/off | `cPointLightComponent::vf15` 0x1809BC5C0 / `cSpotLightComponent::vf15` 0x1809BF010 (on unless `DayNightCycle` and not night), per frame `vf5_o40` 0x1809BC230 / 0x1809BE680 (follows the flag, flicker table) |
| Saved instance values | `cPointLightComponent::ApplyBlueprint` 0x1809BBE60 copies blueprint Radius/Colour/CastShadow to +0x64/+0x68/+0x78 only while `Saved` (+0x79) is 0, then sets it; `cSpotLightComponent::ApplyBlueprint` 0x1809BE280 the same with Radius/Phi/Theta/Colour/CastShadow and `Saved` at +0x81. Field tables (name, getter, setter): point 0x181651110…0x181651250, spot 0x181651290…0x181651490 |
| Light creation, per-light data | `cLightManager::AddPointLight` 0x18095B5A0 (radius, colour, cast shadow, projected texture), `AddSpotLight` 0x18095B7A0; the batch draw copies colour (+0x60), position and radius (+0x80) unscaled: `0x18095EC90` |
| Light manager (culling, no limit) | `cLightManager::vf39` 0x18095DC30 (rig pass), `vf40` 0x18095CDF0 |
| Glare and ghosts | `cHeadLightFlareComponent::vf1_o40` 0x1809C76F0, `vf8` 0x1809C71D0; quad scaler 0x1809C8600 |
| Vehicle light cache | `cRailVehicle::RefreshLightsAndAttachMatrix_o8` 0x180C070E0 (component slot 16, flag arg). With the flag set it clears and refills the vehicle's cached light list (vector at +848, 24-byte entries) by enumerating the model's children named `Fwd_Headlight` (type 0), `Fwd_Taillight` (1), `Bwd_Headlight` (2), `Bwd_Taillight` (3), resets the entity's light state to -1 on all four channels, then pushes a has-lights bool back to the entity. Always (flag or not) it then recomputes the attach matrix (+464, with +460 the start node): the product of the node transforms from the blueprint's named node (blueprint +488) along the skeleton chain, then rigidly inverted. Helpers: `Matrix44_MulInPlace` 0x1807894D0, `Matrix44_InvertRigid` 0x180962210, `cRailVehicle::GetBlueprintDeref` 0x180C16170 |
| Script setters | `cPointLightComponent::Lua_Activate`, `cSpotLightComponent::Lua_Activate` / `Lua_SetRange` / `Lua_SetUmbraAngle` / `Lua_SetPenumbraAngle` (offsets +100 range, +104 umbra, +108 penumbra) |

## Open questions
Q94 (lamp limit, glare size growth), Q96 (initial state, projected texture, shadows) in
`../../tsc-engine/QUESTIONS.md`.

## Day and night parts of a model
`cModel::FindDayNightObjects` 0x1809F16F0 scans a model's named objects: the last whose name ends in `_night` or contains `night`
(case-insensitive) is the night part, the last ending in `_day` the day part. Each frame `cModel` 0x1809F1CF0 reads
`cTimeOfDay::IsNight` (flags 0x10 force night, 0x20 force day) and shows the night part only at night, the day part only by day.
This is what keeps glow quads and lit windows off in daytime; the glow shader itself has no time-of-day input.
