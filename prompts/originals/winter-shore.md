# 原文: 冬の浜と波（雪の海岸、雪と砂、波打ち際、夕方の波）

[作品とレシピ](../owner-works/README.ja.md) | [雛形: 砂浜](../templates/sandy-beach.ja.md) | [Works and recipes](../owner-works/README.md) | [Template: sandy beach](../templates/sandy-beach.md)

> 原文から除いたもの: ローカルの絶対パス、内部の案件名、第三者の参考映像と画像の所在、担当と工程の管理、マシンの事情、ファイル名（`[…]`）。除いた箇所のほかは一字も変えていません。
>
> これらは、オーナーの希望を受けた GrokBot が、実装するエージェント（Codex、Claude Code）に宛てて書いた依頼文です。文中の目標画像（approved target）と参考映像は公開していません。本文は主に英語です。オーナー自身の言葉は「」の引用として残っています。
>
> *Excerpts of the real requests. GrokBot wrote them for the coding agents from the wishes of the owner, whose own words appear in Japanese quotation marks. The target pictures and reference videos they mention are not published. Removed parts are marked `[…]`. Nothing else was changed.*

4 本は同じレンダラーから枝分かれしました。最初が「雪の海岸」（30秒）で、残りの 3 本（各15秒）はその一部に寄った作品です。依頼文での仮題は、「雪と砂」が SNOW & SAND MACRO、「波打ち際」が SURF EDGE MACRO、「夕方の波」が SUNSET WAVES MACRO でした。

---

## 雪の海岸

```text
[…]

The user's explicit creative goal:
- **Snow-dusted riverside/lakeshore water's edge** (雪化粧の川辺の波打ち際).
- Unify **snow texture** and **water/splash/spray texture** seamlessly into one cohesive natural landscape (shared ~130 mm unifying scale across snow edge, snow drift relief, and lacy foam holes).
- Incorporate rich **atmospheric perspective (空気遠近法)** (asymmetric cool-left vs warm-right aerial haze, vertical mountain ridge extinction, low-sun horizon clouds).
- **Surpass the original reference video purely through texture realism, light, and micro-particle authenticity** (100% original procedural 3D CGI, zero AI video generation).

[…]

1. **3D Scene Architecture & Unifying Shoreline Composition**:
   - Camera: 3840×2160 (16:9), focal length ~3210 px (~61.8° HFOV), height ~1.5 m, gentle cinematic 30.000 s (900 frames @ 30 fps) natural movement (subtle slow breathing pan/glide along the snowy bank, zero jerky motion).
   - Terrain & shoreline: Foreground snow blanket with multi-scale wind-sculpted drifts (100–200 mm primary + fine crystalline micro-bumps), slushy melt transition zone, wet dark-brown sand & organic shoreline grit/pebbles/twigs with specular water-film sheen, shallow refracted sand-bed inlet.
   - Water & waves: Physically inspired multi-component directional Gerstner + shoaling shoreline wave train (30 s continuous natural wave sets), breaking wave crests, lacy aerated white/warm-tinted foam advected over swash/backwash, subsurface shallow-water Beer-Lambert transmission & Snell refraction over wet sand.
   - Distant landscape & sky: Layered distant snowy/slate mountain ridges across the water, asymmetric overcast-to-warm-break sky dome, off-screen warm sunlit cloud patches (elevations 9–19°) that drive the warm golden-amber reflections on the wet water film […], and in-frame low-sun golden horizon clouds.
2. **Lighting, Color-Temperature Split & ACES/AgX Filmic Tonemapping**:
   - Low-angle raking warm sun break (4–6° elevation, K = 0.14–0.22) so snow micro-relief pops with crisp sunlit facets without fake bump noise.
   - Cool overcast skylight fill + snow shadow blue-cyan tint with R/B floor >= 0.79× flat snow (no fake oversaturated blue hollows).
   - Distinct color temperatures: cool blue-tinted snow (L* ~79–91), warmer bubbly foam (R/B 1.16–1.42× snow), warm amber water-film reflections, dark slate-teal deep wave troughs, warm translucent shallow sand water.
   - Clean ACES/AgX filmic tonemapping to BT.709 sRGB with subtle blue-noise dithering to prevent sky/haze banding.
3. **Asymmetric Atmospheric Perspective (空気遠近法)**:
   - […]: `L = B*exp(-tau) + A(azimuth)*(1 - exp(-tau))` interpolating smoothly from cool blue-slate haze left to warm amber-grey haze right, with altitude-dependent optical depth so mountain upper slopes dissolve naturally into the sky.
4. **4K Photoreal Micro-Particle & Volumetric Veil System**:
   - Wind-driven snow spindrift volumetric veil hugging the snow bank & wave edge.
   - Cold shoreline water-surface vapor/mist veil.
   - Ballistic wave-crest water spray droplets (>= 2 mm) & fine splash clusters with backlit Mie forward-scattering glow (zero cartoon/snowglobe look).
   - View-dependent crystalline snow micro-glints (tiny sub-pixel/1-px specular sparkles on sunlit snow facets).
5. **Beauty⇔Clay 1-Frame Hard Cut Schedule**:
   - 2 Clay sections totaling exactly **270 frames**:
     - Section 1: frames `270..=449` (9.000s–15.000s, 180 frames)
     - Section 2: frames `690..=779` (23.000s–26.000s, 90 frames)
   - Both Beauty and Clay passes read the EXACT same deterministic scene/wave/foam/spray geometry for frame `f`, guaranteeing **0 px silhouette/edge parity**.
   - Clay pass MUST be strictly achromatic matte studio clay (`R == G == B` for every single pixel, `max(|R-G|, |G-B|, |R-B|) == 0`) with crisp directional key + ambient occlusion shading showing snow relief, wave geometry, foam clusters, and spray droplets clearly.

[…]
```

## 雪と砂の接写

```text
[…]

### 2. Low, Intimate Macro Close-Up Camera
- Redesign `Camera::at(frame)` so the viewer is **low and close** to the jagged melted/eroded snow-to-wet-sand boundary (e.g., camera height ~0.42–0.65 m above the shoreline, looking down/obliquely along the snow edge at ~1.5–4.5 m distance, framing the sweeping diagonal of thick wind-sculpted snow bank -> eroded slush margin -> granular wet sand -> gentle shallow lapping water edge at the lower/farther edge so snow, sand, and water feel unified in one real place).
- Ensure smooth, deliberate slow glide along the snow-sand boundary over 15.0 s, with zero jerky motion, zero clipping into terrain/snow, and rich foreground-to-midground parallax.
- Keep the horizon / sky / distant water naturally placed (or subtly visible at the top band) so warm golden low-angle sky reflections catch on the wet sand water film.

### 3. Multi-Scale Snow, Slush & Wet Sand Micro-Detail Upgrades
Make the close-up hold up under **1:1 native 4K inspection**:
- **Snow**: Wind-sculpted snow drifts and crisp scalloped melt ledges; cool twilight-blue subsurface scattering in hollows and undercut shadows; crisp low-angle raking golden sunlight revealing fine granular snow texture & sparkling micro ice crystal glints (physically plausible density & size, not noisy white confetti).
- **Melt Margin / Chunky Wet Slush**: Irregular eroded snow border with translucent/darkened saturated slush chunks, granular ice-water transition, and darkened capillary-wet halo in the adjacent sand.
- **Wet Sand & Debris Micro-Detail**: High-frequency granular wet sand micro-relief with a thin specular water film catching warm golden sky & low sun reflections; tiny scattered dark/pale pebbles (with micro-shadowing/contact AO and wet specular); fine dry twigs/reeds/stalks resting along the wrack/melt line; and subtle drifting **snow spindrift micro-particles** catching warm golden backlight.
- **Unified Water Edge**: Gentle shallow water film / swash lapping softly at the lower/seaward edge of the wet sand, with realistic refraction/wetness darkening and fine foam trace, unifying snow, sand, and water in one real place.
- Ensure **zero NaN/Inf**, zero banding, zero geometric seams/artifacts, and natural ACES/AgX filmic tonemapping.

[…]
```

## 波打ち際の接写

```text
[…]

- **Theme ("SURF EDGE MACRO" — 波打ち際クローズアップ)**:
  - Oblique close-up camera (lower and much closer to the waterline than the wide shot) tracking smoothly along the active breaking winter shoreline where cold clear water washes across warm wet sand and snow-rimmed pebbles/stones.
  - **Shallow swash refraction & caustics**: Crystal-clear shallow swash with Snell refraction (`n = 1.333`) and crisp subtle caustics revealing submerged sand grains, micro-ripples, and small rounded shoreline pebbles/stones beneath the thin moving water sheet.
  - **Lacy sea foam & wet-sand specular mirror**: Bubbly, lacy white sea foam expanding as waves break, draining back down the slope and leaving a mirror-like wet-sand specular film that catches warm golden horizon/low-cloud reflections.
  - **Ballistic 3D spray droplets & fine mist**: Visible 3D airborne water spray droplets and fine mist bursting off breaking wave crests (make sure droplets have believable scale, lighting/backlit glints, and crisp motion arc).
  - **Snow-bank edge framing**: Keep a touch of snow-dusted shore / snow-bank edge with micro-crystalline texture along the upper shoreline edge so it unmistakably belongs to the same snowy shoreline world.
  - **Zero artifacts**: No simulation boundary walls visible in frame, no straight edge cutoffs, no floating geometry, no NaN/black pixels, no over-saturated neon tints.

[…]
```

### 途中の描き直し

最初の絵は引きすぎていました。オーナーの言葉を引いて、寄り直すよう求めた箇所です。

```text
[…]

The user asked for close-up technical showcases ("パーツにクローズアップして技術を見せる"). The brief: "Oblique close-up camera (lower and much closer to the waterline than the wide shot) tracking smoothly along the active breaking winter shoreline". The current full frames (look at […]) are still a fairly wide view: horizon, mountains and several wave lines fill the frame, and the surf edge is small. Reframe to a genuine close-up / macro of the surf edge: the breaking wave curl, transparent shallow swash over wet sand with refraction (n=1.333), submerged pebbles, caustics, lacy foam and wet-sand specular sheen should dominate the frame, with a touch of the snow-rimmed upper shore edge still visible for context. A longer focal length (scene::FOCAL is 4200 px) and/or lower/closer camera, and a lower horizon, are options — check every place FOCAL is used ([…] sky/mountain maps!) so nothing breaks. Keep the camera motion smooth and deterministic. Keep the timeline: 450 frames, Clay F150–F254.

[…]
```

## 夕方の波

```text
[…]

1. **Low Water-Skimming Telephoto / Medium-Telephoto Composition**:
   - Skim low over rolling, choppy slate-blue waves catching a low sunset (~6°–10° sun elevation, positioned slightly off-axis across the water so the sun path cuts diagonally across the rolling wave crests!).
   - Focal length ~4800–6200 px (medium-telephoto compression, e.g., ~85–115mm equiv on 3840px width) at a low grazing camera height (~0.55–0.95 m above still water) looking across a field of active rolling/breaking waves toward hazy snow-dusted distant ridges on the far horizon.
   - Smooth, cinematic 15.000 s camera motion (subtle low-altitude drift/breathing glide tracking the wave sets; zero jerky motion, zero clipping into water).
   - Keep wave geometry dense, sculptural, multi-scale (primary rolling swells + steep wind-chop + capillary ripples + curling/cresting whitecaps) so even in Clay pass the water surface looks like a museum-grade high-res 3D fluid sculpture!

2. **Intense Warm-vs-Cool Sunset Optical Contrast**:
   - **Blazing golden-amber sun glints & glitter path**: crisp, physically plausible GGX/Beckmann microfacet specular highlights dancing across capillary ripples and steep wave faces (HDR bloom/halos controlled cleanly by ACES/AgX filmic tonemapping, never clipped muddy orange).
   - **Translucent backlit wave-crest subsurface glow (SSS)**: when thin wave crests rise between the camera and the low sun, transmit rich warm-amber / teal-gold backlit subsurface scatter through the crest tips!
   - **Deep cold indigo / slate-blue shadowed wave troughs**: dramatic cool-twilight shadow troughs reflecting dark storm clouds overhead, creating a breathtaking warm-gold vs. deep-indigo chiaroscuro.
   - **Backlit sea spray, spindrift & lacy foam**: dense wind-whipped droplets and spindrift plumes ripped off breaking crests, rim-lit in luminous golden-amber/warm-white against dark wave troughs and storm clouds.

3. **Physically Grounded Atmospheric Perspective (空気遠近法)**:
   - Layered golden Mie forward-scattering mist rising off the rolling surf, with vertical height falloff and directional sun-angle phase function (Henyey-Greenstein).
   - Storm-cloud dramatic evening sky: brooding slate-indigo storm clouds above with a glowing molten amber-apricot sunset horizon band breaking underneath.
   - Distant snow-dusted mountain ridges layered into the hazy sunset horizon with realistic aerial extinction and warm horizon glow.

[…]

   - **Strictly Achromatic Matte Neutral Grey Clay**: Every pixel in Clay pass MUST satisfy `|R-G| = |G-B| = 0` (`max_channel_diff == 0`). Make sure Clay shading has crisp sculptural relief (directional key + ambient occlusion + subtle crevice/foam contrast in pure neutral grey) so waves, crests, ripples, and airborne droplets look razor-sharp and unmistakably 3D!

[…]
```
