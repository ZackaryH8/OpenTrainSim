# SilverLining: sky, sun, moon and light colours

Status: draft (read in IDA; the colour model is checked by running the game's own code, 2027-01-01; the drawing is only read)
Related: [silverlining](silverlining.md) (how the game uses the library), [silverlining-clouds](silverlining-clouds.md), [environment](environment.md).
Evidence: `GameManagerVC64.dll` (image base `0x180000000`), `data/SilverLining/SilverLining.config`, `data/SilverLining/Shaders`.

Labels: **CONFIRMED** (read in code or data), **CHECKED** (also run with the `tsc-oracle` and compared with the formula
here), **SUPPORTED**, **HYPOTHESIS**, **UNKNOWN**. Numbers in `code` are config keys with the shipped value.

## Order of work
CONFIRMED, `Sky::vf1`. Inputs: date, time, place, turbidity T = 2.2 (`default-turbidity`, kept to 1.8–8), camera height.
1. Sun and moon places. 2. Sun and moon XYZ, direct and scattered. 3. Sky luminance coefficients. 4. Zenith luminance.
5. Eye adaptation. 6. Ambient. Everything after works from these.
It runs when a relight is due: every 20 s of real time (silverlining.md "Initialisation").

Horizontal axes inside the library are x east, y up, z **south**; the last changes sign on the way to the game (z north).

## Places of the sun, moon and planets
CONFIRMED. Low-precision series; t = Julian centuries from 2000 (terrestrial time), t' the same in universal time.
- Obliquity 0.409093 − 0.000227 t. Sidereal angle 4.894961 + 230121.675315 t' + longitude.
- Sun: M = 6.24 + 628.302 t; longitude = 4.895048 + 628.331951 t + (0.033417 − 0.000084 t) sin M + 0.000351 sin 2M.
- Moon: the usual short series of longitude, latitude and parallax (`Sky::ComputeMoonPosition`); distance × 6378.137 km.
  Phase φ = moon's longitude − sun's, wrapped to 0–2π; lit share (1 − cos φ)/2.
- Precession matrix from t: 0.01118 t, −0.00972 t, 0.01118 t. Refraction is added to the height of the sun (`do-refraction` yes), not of the moon.
- Planets (Mercury, Venus, Mars, Jupiter, Saturn): mean elements of epoch 1990 (`0x1816C88F0`, 9 doubles each: period in years, longitude at epoch,
  longitude of perihelion, eccentricity, half axis, inclination, node, angular size, magnitude). One-step equation of the centre.
  Magnitude = 5 log₁₀(r·ρ/√f) + V₀; Venus = 5 log₁₀(r·ρ) − 4.34 + 0.013 i + 4.2·10⁻⁷ i³, i its phase angle in degrees. Worked out again after an hour.

## Spectral light of the sun
CHECKED over two whole days (21 June and 5 December, 51.5° N, every half hour): largest relative error 3·10⁻⁷.

Bird's SPECTRL2 with 81 samples, λᵢ = 0.38 + 0.005 i µm. θ = zenith angle, c = cos θ. θ ≥ 90° gives zero.

| Quantity | Value |
|---|---|
| Irradiance outside the air H₀ | step lookup, no blending, in the table at `0x1816D00D0` (122 wavelengths in µm, then 122 values): the value of the first wavelength above λᵢ₊₁ |
| Air mass M | 1 / (c + 0.50572 (96.07995 − θ°)^−1.6364) (`air-mass-model` SPECTRL2); M' = M·exp(−height/8435) |
| Haze | β = 0.04608 T − 0.04586; τ = β (2λ)^−α, α = 1.0274 below 0.5 µm, else 1.206 |
| Scattered share of haze | ω = 0.945 exp(−0.095 ln²(λ/0.4)) |
| Ozone mass | Mₒ = 1.003454 / √(c² + 0.006908); amount 0.35 |
| Water | W = 2.5 |
| Rayleigh | Tr = exp(−M' / (λ⁴ (115.6406 − 1.3366/λ²))) |
| Water vapour | Tw = exp(−0.2385 a_w W M' / (1 + 20.07 a_w W M')^0.45) |
| Ozone | To = exp(−0.35 aₒ Mₒ) |
| Mixed gas | Tu = exp(−1.41 a_u M' / (1 + 118.3 a_u M')^0.45) |
| Haze | Ta = exp(−τM'), absorbed part Taa = exp(−(1−ω)τM'), scattered part Tas = exp(−ωτM') |
| Forward share | L = ln 0.35; A = L(1.459 + L(0.1595 + 0.4129 L)); B = L(0.0783 + L(−0.3824 − 0.5874 L)); Fs = 1 − ½exp((A + Bc)c); Fs' is the same with c = 1/1.8 |

Absorption tables (81 doubles each): ozone aₒ `0x1813C66E0`, mixed gas a_u `0x1813C6970`, water a_w `0x1813C6C00`. Use them as they are, odd ozone value at index 63 (0.25) included.

- Direct: D = H₀·Ta·Tr·Tw·To·Tu.
- K = H₀·c·To·Tu·Tw·Taa. From the air R = K (1 − Tr^0.95)/2. From haze A = K·Tr^1.5 (1 − Tas) Fs.
- Sky's own reflection, at a fixed air mass 1.8 (dashes): r = Tu'·Tw'·Taa'·(½(1 − Tr') + (1 − Fs') Tr' (1 − Tas')).
  **Library mistake, to be kept:** here Tr' = exp(−1.8 (115.6406 − 1.3366/λ²)/λ⁴): multiplied, where the published model divides. It is then nearly 0, and
  high-sun scattered light comes out about twice as strong as with the published form.
- From the ground G = (D·c + R + A)·r·g/(1 − r·g), g = 0.3 (`ground-albedo-hosek`).
- Scattered: S = (R + A + G)·(λ + 0.55)^1.8 up to 0.45 µm, without the last factor above; never below 0.

To XYZ: Σ over the 80 rows of the CIE table `0x1813C5F48` (x̄, ȳ, z̄ doubles; row j is 385 + 5j nm) × sample j + 1 (+ `spectrum-red-shift` 0). No step width is multiplied in.

### Low sun and twilight
CHECKED. e = the sun's height in degrees (+ `solar-altitude-offset` 0).
- e > 1: as above. e ≤ 1: the spectrum is that of 1°, then with b = clamp01(−e/2)²: direct × (1 − b); scattered = S(1 − b) + b·(L, L, 2L).
- L(e): linear between the whole degrees of this table, × 0.1 / π (`twilight-scale` 0.1); 0 outside it.

| e | 5 | 4 | 3 | 2 | 1 | 0 | −1 | −2 | −3 | −4 | −5 | −6 | −7 | −8 | −9 | −10 | −11 | −12 | −13 | −14 | −15 | −16 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| L | 2200 | 1800 | 1400 | 1200 | 710 | 400 | 190 | 77 | 28 | 9.4 | 2.9 | 0.9 | 0.3 | 0.11 | 0.047 | 0.021 | 0.0092 | 0.0031 | 0.0022 | 0.0019 | 0.0018 | 0.0018 |

  (L, L, 2L) is the twilight chromaticity x = y = 0.25.
- Overcast (silverlining.md "Overcast"), blend B: direct × ((1 − B) + B·Td), scattered × ((1 − B) + B·Ta). The moon's two lights are scaled the same way. CHECKED.
- A second set for clouds is the same at height 0 when the camera is at 1000 m or more, else a copy.

## Moon and night
CHECKED (10⁻⁷).
- The same spectrum code and the same H₀ table, with the moon's zenith angle; then × 0.4 Lm direct (`moon-transmission-scale`), × 1 Lm scattered.
- Lm = (0.095 f(φ) + 1905 f(π − φ)) · 4.3502279184·10¹¹/(3 d²) · 683/3.14 · 0.001, d in metres, both angles at least 0.001 (the second wrapped to be positive);
  f(p) = 1 − sin(p/2) tan(p/2) ln(cot(p/4)). Below the horizon × exp(1.1247 · height in degrees).
- Night glow: N = (2·10⁻⁶ + 1.2·10⁻⁷ + 3·10⁻⁸ + 5.1·10⁻⁸ + 9.1·10⁻⁹ + 9.1·10⁻¹⁰ + light pollution 0) · 683/3.14 · 0.001 · exp(−height/8435) = 4.8093·10⁻⁷ at the ground.

## Tone mapping
CHECKED. Night sight and day sight mixed (Durand and Ferwerda); all logarithms natural.
- Adaptation XYZ = sun scattered + moon scattered + moon direct, Y + 1000 N. Rod light R(X,Y,Z) = max(0, −0.702 X + 1.039 Y + 0.433 Z).
  Yₐ and Rₐ are both divided by `brightness` 0.7.
- Day threshold tp(x), l = ln x: l ≤ −2.6 → e^−0.72; l ≥ 1.9 → e^(l − 1.255); else exp((0.249 l + 0.65)^2.7 − 0.72).
- Night threshold ts(x): l ≤ −3.94 → e^−2.86; l ≥ −1.44 → e^(l − 0.395); else exp((0.405 l + 1.6)^2.18 − 2.86).
- mR = tp(100)/ts(Rₐ), mC = tp(100)/tp(Yₐ), k = max(0, (100 − 0.25 Rₐ)/(100 + Rₐ)).
- A colour C: C' = (s·R(C)·k·mR + C (1 − k) mC)/100, s = (0.3, 0.3, 0.4).

Matrices (rows):
- **P**, for lights: (2.37067, −0.90004, −0.470634), (−0.513885, 1.4253, 0.0885814), (0.00529818, −0.0146949, 1.0094).
- **Q**, for the sky: (3.240479, −1.53715, −0.498535), (−0.969256, 1.875992, 0.041556), (0.055648, −0.204043, 1.057311).

**Finish** F: if a channel is negative, take the smallest from all three; if the largest is above 1, divide all by it; then each ^(1/2.4).

## Light colours
CHECKED.
| Colour | Value |
|---|---|
| Sun | F(P · C'(1.0 · sun direct)) |
| Moon | F(P · C'(0.25 · moon direct)) |
| Ambient | q = C'(sun scattered + (0, 1000 N, 0)) + C'(0.25 · moon scattered), each channel at most 1; v = P·q; **grey**: all three channels = the green of v; then F |
| Light on clouds | the sun's and moon's C' of the second set added, then P and F |

1.0 and 0.25 are `sun-luminance-scale` and `moon-luminance-scale`. Above `atmosphere-height` (100 km) the colours fade to the light in space; no train gets there.

## Brightness of the sky
CHECKED: 7 times × 20 directions, luminance to 10⁻⁹, final colour to 3·10⁻⁸.

1. Zenith: x, y of the scattered XYZ (0.2 if black). Yz = (N + Y_sun/1000)·exp(−height/8435); the moon's Yz = Y_moon/1000 · 0.01 · the same (`moon-brightness-scale`).
2. Perez, with θ from the zenith and γ from the body: P(θ, γ) = (1 + A e^(B/cos θ))(1 + C e^(Dγ) + E cos²γ). The value in a direction = zenith value · P(θ, γ)/P(0, θ_body), for Y, x and y each.
   Coefficients are Preetham's linear functions of T.
3. Hosek–Wilkie (`default-sky-model`; the sun only): the published XYZ data set, turbidity and albedo (0.3) blended linearly, the sun's height as (e/90°)^⅓ in a quintic Bézier curve. Tables:
   coefficients `0x1816C8AA0`, `0x1816CB020`, `0x1816CD5A0`; radiances `0x1816CAC60`, `0x1816CD1E0`, `0x1816CF760` (X, Y, Z). Y is used as it comes, × exp(−height/8435). cos θ is kept above 0.
4. Sun's sky = Hosek (1 − m) + Perez m, on x, y and Y each: m = 0 for e > 1°, 1 − e for 0 to 1°, 1 below 0.
5. The moon's sky is Perez only.
6. Overcast blend B, last: Y → Y(1 − B) + B·Yz (1 + 2 cos θ)/3, x → 0.31, y → 0.316. For the moon the factor is 1 + (2/3) cos θ (another slip of the library, to be kept).
7. Colour in a direction: direction's y at least 0.01; both bodies to XYZ, added, × 1000, C', Q, F.
   Fog over the sky then mixes to the fog colour by 1 − exp(−density·depth/|cos θ|), only with the library's fog on.

**Horizon colour** (the 20 km haze and the fog of rain): XYZ mean of 8 directions spread evenly over the camera's horizontal field of view, both edges included (step = angle/7), before C', Q and F.
Their height is +0.0008 rad: the 40 m the box is lowered, seen from 50000 m.

## Reference values
CHECKED: output of the game's code, 51.5° N 0.1° W, time zone 0, T = 2.2, camera at height 0. The horizon is for a field of view of 1 rad. For unit tests.

| Date, hour | Sun height | Sun | Moon | Ambient | Zenith | Horizon west | Horizon east |
|---|---|---|---|---|---|---|---|
| 21 Jun 0:00 | −15.0° | 0 | 0 | 0.0532 | 0.0563 0.0546 0.0611 | 0.0853 0.0827 0.0925 | 0.0852 0.0825 0.0924 |
| 3:00 | −5.5° | 0 | 0 | 0.3365 | 0.3379 0.3273 0.3665 | 0.4995 0.4838 0.5415 | 0.6002 0.5812 0.6505 |
| 3:30 | −2.2° | 0 | 0 | 0.4049 | 0.3919 0.3926 0.4604 | 0.6463 0.6069 0.6556 | 0.8493 0.7723 0.8098 |
| 3:45 | −0.1° | 1 0.6311 0.2186 | 0 | 0.8755 | 0.7637 0.8474 1 | 1 0.8893 0.7129 | 1 0.8304 0.5486 |
| 4:00 | 1.5° | 1 0.6755 0.2774 | 0 | 0.8826 | 0.8704 0.9279 1 | 1 0.7174 0.3415 | 1 0.7461 0.3949 |
| 5:00 | 9.2° | 1 0.9257 0.7424 | 0 | 0.8816 | 0.6357 0.7817 1 | 1 0.9718 0.7644 | 1 0.9034 0.6564 |
| 7:00 | 27.0° | 0.9914 1 0.9365 | 0.004 | 0.8800 | 0.5495 0.7053 0.9531 | 0.9012 1 0.9609 | 0.9532 1 0.9255 |
| 12:00 | 61.9° | 0.9673 1 0.9779 | 0.004 | 0.8774 | 0.5834 0.7228 0.9775 | 0.9379 1 0.9773 | 0.9382 1 0.9770 |
| 5 Dec 0:00 | −60.8° | 0 | 0.1754 0.1865 0.2005 | 0.1452 | 0.0390 0.0384 0.0433 | 0.0592 0.0560 0.0592 | 0.0821 0.0754 0.0766 |
| 12:00 | 16.1° | 1 0.9777 0.8661 | 0 | 0.8816 | 0.5848 0.7391 0.9799 | 0.9551 1 0.8890 | 0.9532 1 0.8906 |
| 16:00 | −1.6° | 1 0.6325 0.2290 | 0 | 0.7927 | 0.7010 0.7736 0.9142 | 1 0.8286 0.5391 | 1 0.8902 0.7247 |
| 21 Jun 12:00, overcast 0.9 | 61.9° | 0.9673 1 0.9779 | 0.004 | 0.8774 | 0.9191 0.9041 0.9779 | 0.9274 0.9070 0.9475 | 0.9276 0.9072 0.9477 |
| 4:00, overcast 0.9 | 1.5° | 1 0.6777 0.2909 | 0 | 0.7955 | 0.9679 0.9455 1 | 1 0.9254 0.9375 | 1 0.9318 0.9452 |

By day the sun's colour is always cut to 1 and the ambient is near 0.88 whatever the cloud: full cover changes the sky's colour, not the lights.

## Drawing the sky
CONFIRMED in code and shaders, not compared with a picture.
- A box of 100000 m (`sky-box-size`) round the camera, 40 × 40 squares a side, lowered 40 m. Shader `Sky-Hosek-Wilkie`; its constants come from "Brightness of the sky".
- **Sun**: a board at half the box, 1° × 1.802816901 wide (the picture's margin), colour F of the direct light made to have a largest channel of 1, going to white with height.
  Glow: `radial-glow.tga`, 3.0° wide, strength 0.08 × tone-mapped Y of the sun. Not drawn below the horizon.
- **Moon**: picture `moonday⌊30 φ/2π⌋`, colour F(direct) × 2.0 × dimming: 0.1 by day rising to 1 with the sun 20° down. 1° wide. Turned to the sun's side. No glow.
- Sun, glow and moon are blended source colour / one.
- **Stars**: drawn while the sun's zenith Yz < 0.01 and no overcast blend. Catalogue built into the DLL at `0x1813C7080` (1572 stars of 48 bytes: magnitude, right ascension, declination in radians,
  3 colour bytes, yearly motion in both), the same as `starcat.csv`. Plus the five planets. Points of size 1, added to the picture, at half the box.
  Magnitude m has −2 added (`star-magnitude-adjustment`). Strength: l = 100^(−m/5), then l/(l^⅔ + 0.02) × (1 − min(1, light pollution/0.01)). Fog takes them by exp(−density·distance/cos θ).
- **Lens flare**: on by default (the game never turns it off). `hex.tga` boards on the line from the sun through the middle of the screen, place × the sun's screen place, half size = size × 0.2,
  colour × 0.7 × (1 − covered), blended one / inverse source colour:

| Size, place | Colour |
|---|---|
| (0.5, 1) | 1, 0, 0 |
| (0.1, 0.75) (0.1, 0.7) (0.2, 0.5) (0.25, 0.4) (0.3, 0.2) (0.3, 0.1) | 0, 0.216, 0.436 |
| (0.2, 0) (0.25, 0.1) (0.3, −0.25) (0.2, −0.4) (1, −2) | 0.682, 0.341, 0 |
| (0.25, −0.6) (0.3, −1) (0.4, −1.3) (0.7, −1.6) | 0.533, 0.647, 0.086 |

  Covered = 1 − share of a sun-sized board that is seen (occlusion query), + 4 Σ(1 − c)² over the channels c of the picture at the sun's place, 0 to 1. Nothing with the sun off the screen or down.
- **Rays** (`CrepuscularEffect`): off in every shipped weather (0). Radial blur from the sun in a 512 picture: 100 samples, density 1, weight 4, decay 0.99, exposure 0.0037 × strength. None under full overcast.

Blend numbers in the code: 1 one, 2 source colour, 3 inverse source colour, 4 source alpha, 5 inverse source alpha, 6 and 7 destination colour and its inverse
(CONFIRMED in `SilverLiningDirectX9-MT-DLL.dll`).

## Open
- No picture of the game has been compared. The drawing part rests on reading alone.

## IDA references
All `SilverLining::`.
| Function | Address | There |
|---|---|---|
| `Sky::vf1` | `0x181098fc0` | order of work |
| `Sky::UpdateEphemeris`, `ComputeSunPosition`, `ComputeMoonPosition` | `0x1810900d0`, `0x18108f7f0`, `0x18108ea20` | places |
| `Ephemeris::ComputePlanet`, `Refract` | `0x18108f2a0`, `0x18108fed0` | planets, refraction |
| `Spectrum::ComputeDirectAndScattered`, `ToXYZ` | `0x1810d1570`, `0x1810d2280` | spectrum |
| (solar spectrum constructor) | `0x1810d25b0` | H₀ |
| `Sky::ComputeSun`, `ComputeMoon`, `InitTwilightLuminances` | `0x181093870`, `0x181092e00`, `0x181097a80` | XYZ at sky +0x608 (sun direct), +0x620 (moon direct), +0x668 (sun scattered), +0x680 (moon scattered) |
| `Sky::GetMoonLuminance`, `GetNightGlow` | `0x181097e70`, `0x1810980d0` | |
| `LuminanceMapper::SetAdaptation`, `MapXYZ` | `0x1810bf360`, `0x1810bf170` | tone mapping; thresholds `0x1810bf030`, `0x1810bf2c0` |
| `Sky::ApplyGamma` | `0x1810925a0` | F; matrices `0x1816CFB50` (P), `0x1816CFC20` (Q) |
| `Sky::GetSunColor`, `GetMoonColor`, `ComputeAmbient`, `GetCloudLightColor` | `0x181096fa0`, `0x181096b90`, `0x1810944f0`, `0x1810972d0` | |
| `Sky::ComputeZenith`, `ComputePerezCoefficients`, `ComputeHosekWilkieCoefficients` | `0x18109b410`, `0x18109a630`, `0x1810990c0` | |
| `Sky::GetSunSkyLuminance`, `GetMoonSkyLuminance` | `0x1810983b0`, `0x181098800` | |
| `Sky::GetSkyColor`, `ComputeHorizonColor`, `GetOvercastHorizonColor` | `0x181098b30`, `0x1810963b0`, `0x181096de0` | |
| `Sky::vf11`, `DrawSun`, `DrawMoon` | `0x1810949b0`, `0x181095bf0`, `0x1810953d0` | drawing |
| `Stars::Draw`, `UpdatePlanets` | `0x1810d38c0`, `0x1810d4ac0` | |
| `LensFlare::LoadElements`, `GetVisibility`, `Draw` | `0x18109e2f0`, `0x18109f1c0`, `0x18109dcb0` | |
