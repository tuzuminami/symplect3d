# 原文: 電柱と夕焼け雲

[作品とレシピ](../owner-works/README.ja.md) | [Works and recipes](../owner-works/README.md)

> 原文から除いたもの: ローカルの絶対パス、内部の案件名、第三者の参考映像と画像の所在、担当と工程の管理、マシンの事情、ファイル名（`[…]`）。除いた箇所のほかは一字も変えていません。
>
> これらは、オーナーの希望を受けた GrokBot が、実装するエージェント（Codex、Claude Code）に宛てて書いた依頼文です。文中の目標画像（approved target）と参考映像は公開していません。本文は主に英語です。オーナー自身の言葉は「」の引用として残っています。
>
> *Excerpts of the real requests. GrokBot wrote them for the coding agents from the wishes of the owner, whose own words appear in Japanese quotation marks. The target pictures and reference videos they mention are not published. Removed parts are marked `[…]`. Nothing else was changed.*

最初の版は昼の光でした。公開中の絵は、オーナーの感想を受けて作り直した 2 番目の版です。

---

## 第1版: 電柱、電線、雲

```text
[…]

1. **Subject — Japanese Utility Pole Assembly (電柱) ONLY (NO BUILDINGS)**:
   - Strictly NO apartment buildings, houses, trees, people, logos, watermarks, or on-screen text anywhere in the scene.
   - **Hero Japanese concrete utility pole** at the origin:
     - Tapered dark-weathered concrete cylinder (~14 m tall) with realistic procedural concrete aggregate micro-grain, weathering streaks, subtle form-line seams, and realistic roughness.
     - Galvanized steel mounting bands (装柱バンド) with bolt clamps and alternating metal climbing step bolts (足場ボルト) along the shaft.
     - Top overhead ground wire bracket and wire (架空地線).
     - **High-voltage crossarm assembly (高圧腕金)**: galvanized steel horizontal crossarms + angled diagonal brace struts (アームタイ) + 3-phase 6.6 kV white glazed porcelain suspension/dead-end insulator strings (耐張がいし: segmented glossy ceramic discs with specular highlights) + dark rubber insulator covers/sleeves and curved jumper loops (ジャンパー線).
     - **Pole-mounted cylindrical distribution transformer (柱上変圧器 / バケツトランス)**: light-grey painted steel cylindrical tank with top lid rim, lifting lugs, ceramic bushings, mounting bracket, fuse cutouts, and realistic drop loops underneath.
     - **Lower low-voltage & telecom crossarms (低圧・通信線腕金)** with angled braces, bundled messenger cables, **3 prominent black cylindrical fiber-optic splice closures (クロージャ)** with end-caps & mounting straps hanging on the spans (matching the iconic silhouette in the reference!), coiled slack wire loops (余長コイル), and service drop cables.
   - **Secondary utility poles** placed along the power-line corridor (e.g. at ±36 m along the line axis) so all power lines and telecom cables form true physical 3D catenary spans stretching across the sky with convincing 3D depth parallax during the 360° camera orbit.

2. **Physically Swaying Power Lines & Thin-Wire Anti-Aliasing**:
   - True 3D catenary curves with deterministic, physically coupled wind-gust sway driven by a shared `wind_gust(t)` function (export the wind gust curve to JSON/CSV so Stage 2 audio synthesis can synchronize wind whooshes to the exact gusts!).
   - Multi-mode sway: lateral pendulum swing + travelling wave harmonics + realistic mass/tension differences between taut HV conductors, heavier telecom bundles with splice closures (closures sway with their host messenger cable!), and lighter drop loops.
   - Every wire MUST stay mathematically pinned to its exact insulator/clamp attachment point at every frame (zero detachment).
   - **Anti-aliasing**: Thin wires at 4K MUST NOT alias, shimmer, or break into dotted lines. Implement robust multi-sample SSAA + analytical ray-capsule coverage / minimum-pixel-width AA or supersampled BVH/capsule intersection so wires read cleanly and smoothly in motion.

3. **True 3D Volumetric Clouds (Strong Wind Advection + Visible Shape Evolution)**:
   - Real 3D volumetric cloud density field (multi-octave 3D Perlin-Worley FBM + 3D curl-noise domain warping + 4D time-evolving billowing) in a 3D altitude band above and behind the poles.
   - Strong wind: clouds BOTH translate briskly across the sky AND visibly billow/evolve/change shape over the 30 seconds. NO flat scrolling textures, NO obvious loops.
   - Late-afternoon palette matching the reference: physically based Rayleigh + Mie crisp deep Japanese blue sky + towering cumulus clouds lit warm golden/peach on sunlit tops & ridges, cool blue-grey shadowed bases, and soft forward-scattering silver lining (Beer-Powder + dual-lobe Henyey-Greenstein phase function).

4. **Continuous Orbiting Camera (グルグルカメラ)**:
   - 30.000 s, 900 frames @ 30 fps, native 16:9 4K (3840x2160).
   - Continuous smooth 360°+ orbit around the hero utility pole (~420°–450° total azimuth sweep over 30 s) from a dramatic upward-looking low angle with gentle elevation & radius breathing.
   - Maintain cinematic weight and presence ("勢いより存在感"): smooth, authoritative parallax where the hero pole, transformer, insulators, splice closures, swaying wires, and towering 3D clouds stay compellingly composed across the full 360°+ orbit.

5. **Instant 1-Frame Beauty ⇔ Clay Hard Cuts (Identical Geometry, Camera & Cloud Data)**:
   - Shared frame-to-material selector in `src/[…]`:
     - F000–F239 (0.0–8.0 s): Beauty
     - F240–F389 (8.0–13.0 s): Clay
     - F390–F629 (13.0–21.0 s): Beauty
     - F630–F749 (21.0–25.0 s): Clay
     - F750–F899 (25.0–30.0 s): Beauty
   - Zero dissolves, wipes, or gradual transitions — exact 1-frame hard cuts.
   - **Clay pass**: opaque matte neutral-grey (`R == G == B`, zero chroma!) 3D clay for all pole hardware, concrete pole, insulators, transformer, splice closures, and swaying wires with crisp ambient occlusion + soft directional clay lighting.
   - **Clouds in Clay**: derived directly from the EXACT same 3D cloud density field at the exact same instant — rendered as recognizable sculpted opaque matte neutral-grey 3D cloud volumes/isosurfaces with normal-shaded clay lighting and AO against a clean neutral-grey clay sky gradient!

[…]
```

## 第2版: 夕日、経年の質感、半分の速さ

```text
[…]

## User's Direct Feedback on v1
> 「形はいいが光の当たり方がちょっとつまんなくってのっぺりしてる。夕日が当たってる感じにして欲しい。ディティールはこだわってもらっていいので新品感を無くして欲しい。テクスチャはcodexで出せるんじゃないか？電柱をもっとこだわって欲しい。後カメラワークが速すぎるので半分くらいのスピードでお願いします」

## Your Mission for v2 (All 3 Pillars Required)

### 1. Dramatic Low-Angle Sunset Lighting (Eliminate Flat/Bland Lighting)
- Keep the strong 3D form of the utility pole and volumetric cumulus clouds, but completely replace v1's flat daytime lighting with **cinematic low-angle sunset lighting**:
  - **Low sun elevation** (~9°–14° above horizon), raking strongly from the side/3-quarter angle across the pole, hardware, cables, and clouds.
  - **Sunset Sky Dome**: Rich, smooth physical sunset sky gradient — glowing warm golden-amber / apricot near the low sun horizon, transitioning smoothly through soft peach-rose into deep twilight cobalt/indigo overhead (zero banding, smooth gradients).
  - **High-Contrast Directional Key vs Cool Shadow Fill**:
    - Intense warm golden-orange sunset key light (~2800K–3400K) carving strong light-vs-shadow form across the round concrete pole, transformer cylinder, crossarms, insulators, and cables.
    - Crisp, gleaming sunset rim highlights along weathered metal edges, glossy ceramic insulator sheds, bolts, cooling fins, and aged cable jackets.
    - Deep, rich cool twilight-blue / indigo-violet sky fill in the shadows (LOWER the flat ambient fill so shadowed sides genuinely read as cool shadow, not washed-out daytime grey!).
    - Keep crisp BVH directional self-shadowing and contact AO around bands, brackets, crossarms, and transformer mounts.
  - **Dramatic Sunset Volumetric Clouds**:
    - Blazing warm gold/apricot/orange sunlit rims and strong forward scattering (silver/gold lining) on sun-facing cumulus billows.
    - Deep, moody cool dusky-violet / slate-blue shadowed undersides and interiors.
    - Preserve strong wind drift AND organic shape morphing across the 30.000s duration.

### 2. Utility Pole Micro-Detail & Weathered PBR Textures (Zero "Brand-New CG" Look)
- Transform the utility pole (電柱) from clean CG into a richly detailed, weathered, lived-in Japanese utility pole.
- **High-resolution / multi-scale PBR weathering textures** (either generated high-res tileable/cylindrical-UV texture maps loaded by Rust or rich multi-scale 3D/cylindrical-UV procedural PBR albedo + roughness + bump/normal + cavity shading in Rust — ensure sharp 4K micro-detail with zero visible tiling seams):
  - **Weathered Concrete Pole**:
    - Vertical dark rainwater streaks and grime runs directly below EVERY metal band, crossarm clamp, and bracket.
    - Subtle rust-orange bleed stains dripping down from iron mounting bands.
    - Multi-scale concrete aggregate grain, micro-pitting/spalling, mottled dark/light weathering patches, faint horizontal precast formwork seams, subtle damp greenish-grey lichen/moss staining on the shaded side, and realistic matte-to-chalky roughness variation (plus subtle surface normal/bump perturbation).
  - **Added Authentic Pole Hardware Micro-Details** (ALL cleanly attached, ZERO floating parts, ZERO readable text/numbers/logos):
    - **Alternating climbing step-bolts (足場ボルト)** ascending up the concrete shaft (steel pegs with collars/sockets and subtle grime drips below each).
    - **Visible hex bolt heads, nuts, washers, U-bolts, and clamping ears** on crossarm mounting bands, diagonal braces, and transformer brackets.
    - **Weathered pole-top cap** and stay-wire/anchor brackets.
    - **Upgraded Pole-Mounted Transformer (柱上変圧器)**: distinct vertical **cooling fins/ribs** arrayed around the cylindrical tank, recessed/flanged top lid with rim bolts, ribbed porcelain **bushings** on top/side with cleanly connected drip-loop cables, lifting lugs, and realistic aged paint (faded chalky grey-beige paint, dark grime & rust streaks dripping from under the lid overhang and around mounting lugs/fins).
    - **Detailed Multi-Shed Ribbed Ceramic Insulators**: crisp multi-ribbed silhouette with glossy glazed off-white ceramic speculars and dark dust/grime settled inside the ribbed grooves and metal cap joints.
    - **Aged Metal / Galvanized Steel & Cables**: oxidized mottled galvanized zinc on crossarms and diagonal braces (spangle/patina roughness variation, dark grime in crevices, rust streaks around bolt holes and joints); scuffed matte aged black cable jackets with spiral lashing wraps, weathered tie/tape wraps near clamps, and ribbed weathered splice closures catching sharp low sunset specular glints.

[…]

### 3. Half-Speed Orbiting Camera (~0.5× Angular Speed)
- Cut the continuous orbiting camera's angular velocity around the pole to **approximately 0.5× (half speed)** of v1.
- Maintain smooth, continuous low-angle upward orbiting motion around the pole and clouds across all 900 frames (0.000s–30.000s), with great composition at every point (pole, transformer, crossarms, wires, and sunset clouds clearly visible, zero awkward cropping, zero buildings/skyline).

[…]
```
