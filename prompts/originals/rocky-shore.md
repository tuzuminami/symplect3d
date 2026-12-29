# 原文: 岩に砕ける波（磯）

[作品とレシピ](../owner-works/README.ja.md) | [雛形: 磯](../templates/rocky-shore.ja.md) | [Works and recipes](../owner-works/README.md) | [Template: rocky shore](../templates/rocky-shore.md)

> 原文から除いたもの: ローカルの絶対パス、内部の案件名、第三者の参考映像と画像の所在、担当と工程の管理、マシンの事情、ファイル名（`[…]`）。除いた箇所のほかは一字も変えていません。
>
> これらは、オーナーの希望を受けた GrokBot が、実装するエージェント（Codex、Claude Code）に宛てて書いた依頼文です。文中の目標画像（approved target）と参考映像は公開していません。本文は主に英語です。オーナー自身の言葉は「」の引用として残っています。
>
> *Excerpts of the real requests. GrokBot wrote them for the coding agents from the wishes of the owner, whose own words appear in Japanese quotation marks. The target pictures and reference videos they mention are not published. Removed parts are marked `[…]`. Nothing else was changed.*

最初の版の元になった企画書は、[抽象版](../origin/README.ja.md)として公開しています。ここには載せていません。以下は 2 番目と 3 番目の版の依頼です。公開中の絵は 3 番目の版の F270 です。

---

## 第2版: 波が岩に当たる接写（15秒）

```text
[…]

1. CLOSE-UP OBLIQUE HIGH-ANGLE CAMERA (matching the approved target images):
   - Oblique ~28°–35° elevation, three-quarter close-up perspective looking closely into a carved volcanic basalt ria-coast rock channel / shoreline ledge (NOT top-down!).
   - Composition matching target images:
     * Left & lower-left foreground: massive dark volcanic basalt rock ledge, jagged, fractured, tide-eroded, heavily micro-textured, with a drenched glossy wet zone near the waterline and pinpoint specular glints/sparkles.
     * Upper-middle & upper-right back: carved dark volcanic rock channel wall curving diagonally across the upper frame.
     * Right & lower-right: surging ocean water rushing in from the lower-right, funneling into the rock channel and SLAMMING directly into the jagged dark basalt wall right in front of the lens!
   - Subtle natural optical depth of field (slight soft defocus on the closest bottom-left rock edge and farthest upper-right corner, razor-sharp focus on the mid-ground impact splash, flying droplets, and wet rock edge).
   - Subtle, steady, grounded handheld/tripod-like micro-drift or locked close-up camera so every droplet and foam strand reads cleanly without dizzying motion.

2. TEXTURE-FIRST PHOTOREALISM (質感重視):
   - **Tide-carved volcanic basalt**: Multi-scale procedural 3D rock displacement (strata fractures, tide-eroded hollows, jagged crags, sharp basalt ridges, high-frequency porous volcanic grain normals + micro-cavity AO).
   - **Hyper-realistic dynamic wetmap**: Sharp physical contrast between drenched, dark, mirror-glossy specular wet rock (low albedo, sharp GGX/micro-glint specular sparkles where waves & droplets hit, slowly draining/darkening over time) and rough, matte, sun-dried porous basalt higher up.
   - **True 3D fluid + 3D ballistic spray/droplets + frothy foam**:
     * Simulate a physically convincing 15-second (450 frames @ 30 fps) coastal surge sequence with TWO major wave surges slamming into the basalt wall (e.g., Peak Splash #1 right around F140–F160 so the F150 instant hard-cut hits mid-air spray suspension, and Peak Splash #2 around F300–F340 after cutting back to Beauty, followed by foamy receding backwash and glistening wetmap reveal).
     * Genuine 3D ballistic water droplets & splash arcs (thousands of distinct 3D spheres/elongated streaks launched from wave-rock impact velocity fields with gravity, air drag, secondary splashes, varied sizes from fine mist beads to bold 3–8mm foreground droplets!). At 1920x1080 and 3840x2160, individual airborne droplets must be unmistakably crisp and legible against the dark wet basalt rock behind them, just like the approved target image!
     * Dense frothy white foam: multi-layered 3D foam mounds + surface lace/cellular bubble network with soft self-shadowing / subsurface-like shading (not flat white paint!).
   - **Smooth, physically motivated water optics (FIX v1!)**:
     * ZERO painted-on blue/green color boundary!
     * Smooth Beer-Lambert depth absorption: clear emerald-teal over shallow submerged basalt rocks transitioning smoothly into deep cold slate-blue in deeper water, refracted underwater rock detail + subtle caustics, crisp Fresnel sky reflections, natural overcast/broken-cloud coastal daylight, filmic AgX/ACEScg tone mapping. ZERO neon or sci-fi glow!

3. INSTANT 1-FRAME FULL-FRAME HARD CUT BETWEEN BEAUTY & MATTE CLAY:
   - FORBIDDEN: gradual wipes, diagonal sweeps, noisy peel boundaries, blended transitions, glowing cyan masks.
   - REQUIRED: 100% geometrically identical 1-frame full-frame hard cut between:
     * **Beauty Pass**: Full photorealistic shading, wetmap, refraction, Fresnel, specular glints, white foam, translucent/glinting 3D droplets.
     * **Clay Pass**: Completely opaque matte neutral-grey 3D clay (matching the approved Clay target image!). Strip ALL color, water transparency, refraction, and glossy reflections. Every surface — volcanic basalt rock, sculpted churning wave fluid surface, foam mounds, and EVERY individual 3D airborne droplet — is rendered as opaque matte neutral light-to-medium grey clay with crisp ambient occlusion + soft directional studio lighting. Make sure droplets & foam mounds are slightly lighter neutral clay (~0.68–0.82 albedo) vs rock clay (~0.42–0.52 albedo) and sculpted fluid surface (~0.52–0.62 albedo) so the 3D fluid & droplet geometry pops dramatically!
   - Timeline (450 frames @ 30 fps = 15.000 s):
     * F000–F149 (0.0–5.0 s): Pure Photoreal Beauty (Surge #1 enters channel and explodes against basalt wall).
     * F150–F254 (5.0–8.5 s, 3.5 s): Instant 1-frame hard cut to Pure Opaque Matte-Grey 3D Clay (simulation continues seamlessly — viewer watches the clay splash arc, clay droplets fall, and water churn in raw 3D clay!).
     * F255–F449 (8.5–15.0 s, 6.5 s): Instant 1-frame hard cut straight back to Pure Photoreal Beauty (Surge #2 slams in, foamy backwash drains, wet basalt glistens and settles).
     (We will also render a Beauty-only 4K deliverable and a 1080p multi-pass Breakdown deliverable in Stage 2, so design the renderer to support cleanly rendering `beauty`, `clay`, `particles`, and `wetmap_depth` passes from the exact same cached simulation state!)

[…]
```

## 第2版: 途中の品質検査

オーナーの言葉が引用されている箇所と、検査の観点です。

```text
[…]

The user specifically asked: "Opus5.6で節目節目で品質チェックは入れて / 目指すは本物の質感だからね".

[…]

STEP 2: Evaluate strictly against the "本物の質感" (genuine photorealistic texture) bar:
1. Volcanic basalt rock texture: strata fractures, porous grain, wet/dry contrast, glossy specular micro-glints vs dry matte basalt.
2. Water optics: Beer-Lambert depth absorption (smooth emerald-teal to deep slate-blue, ZERO painted boundary), Fresnel sky reflections, natural lighting.
3. 3D airborne droplets & frothy foam: crispness, natural foam lace/cellular variation (check whether any foam strands look artificially stretched or uniform), splash framing at F150 and F315.
4. Clay pass & 1-to-1 geometry alignment: opaque matte neutral grey clay (zero color/transparency), crisp AO, clear separation between rock clay, sculpted wave surface, foam mounds, and airborne clay droplets.
5. Instant 1-frame hard-cut readiness (F149 Beauty -> F150 Clay -> F254 Clay -> F255 Beauty).

[…]
```

## 第3版: 約10倍に寄る（30秒）

「約10倍」は依頼文の呼び方です。後の計算では、実際のカメラの寄りは第2版の約 5.7 倍でした。

```text
[…]

1. **~10x CLOSER MACRO SHORELINE SCALE**:
   - v2 framed a ~2 m rock channel (0.78 m camera height, 6 mm sim grid).
   - v3 zooms **~10x closer right onto the volcanic basalt shoreline impact edge**:
     * Physical domain width framed on screen: roughly **22–34 cm** of tide-carved porous volcanic basalt shoreline!
     * Camera distance: **~15–25 cm** from the primary impact lip, low oblique macro perspective (**~20°–28° elevation**), macro telephoto/normal lens feel (~60–90 mm equiv).
     * Fluid simulation resolution: **~0.8–1.2 mm grid spacing** (with **~0.4–0.6 mm** surface reconstruction) so macro water physics look genuinely tangible, heavy, and alive at 10x magnification!
   - **Macro volcanic basalt micro-geometry**:
     * Porous volcanic vesicles (1–6 mm cavities), sharp micro-fractures, tide-eroded pits, fine crystalline mineral grain, and a crisp wet-to-dry capillary meniscus clinging to the rock lip.
     * Left & foreground: jagged porous wet/dry dark volcanic basalt ledge angled into the frame with glistening wet edge.
     * Right & mid-frame: incoming macro wave surges slamming directly against the basalt impact lip, sending up tearing sheets, ligaments, and crystalline droplets across the focal plane.
     * Background: receding darker wet basalt wall & open cold ocean swell softly falling into natural macro bokeh.
   - **Macro water ligaments, tearing thin sheets, & individual crystalline droplets (0.3 mm–5 mm)**:
     * Crisp refractive highlights, internal caustics on submerged porous rock, surface-tension beads rolling/dripping down wet basalt faces, and lacy cellular micro-foam bubbles breaking and coalescing (NO stretched streaky foam blobs!).
   - **Authentic macro optical Depth of Field (DoF)**:
     * Razor-sharp focal plane right on the shoreline impact lip, glistening wet basalt ridge, and mid-air splash droplets.
     * Smooth, natural optical bokeh on the closest foreground rock corner and farthest background (computed cleanly in post/render with depth-aware CoC so it stays fast and temporally rock-solid!).

2. **FIX BOTH v2 VISUAL CAVEATS (MANDATORY — WILL BE STRICTLY AUDITED IN MILESTONE 1 QA)**:
   - **ZERO wet-rock specular shimmer / flicker**:
     * Use Toksvig / LEAN / filtered micro-normal roughness + mip-filtered/band-limited micro-bump + multi-sample specular AA on drenched dark volcanic basalt so specular highlights glide smoothly across consecutive frames instead of sparkling/jittering!
     * Measure consecutive-frame high-luma specular pixel difference on the wet rock region across F268 -> F269 -> F270 and verify it is smooth and artifact-free.
   - **ZERO thin-water dark olive patch**:
     * Use smooth, continuous Beer-Lambert depth absorption & Fresnel transition from crystal-clear shallow water over submerged basalt into rich emerald-teal and deep cold slate-blue, with ZERO hard depth-threshold seams or dark-green boundary patches!
     * Verify quantitatively in lookdev that shallow-water transition regions have 0% anomalous dark-olive patch artifacts.

3. **30.000 s (900 FRAMES @ 30 FPS) MULTI-SURGE CHOREOGRAPHY & 1-FRAME HARD CUTS**:
   - Choreograph **3–4 distinct incoming macro wave surges & receding lacy backwashes** across 900 frames (e.g., 15 s of real physical time recorded at 0.5x slow-motion = 30.000 s, or tuned physically for weighty macro water motion):
     * `F000–F269` (0:00.0–0:09.0, 270F): **Pure Photoreal Beauty** — Macro Surge #1 building and slamming into the basalt lip, brief drainage, then Macro Surge #2 surging hard into F270!
     * `F270–F449` (0:09.0–0:15.0, 180F): **Instant 1-frame hard cut to Pure Opaque Matte-Grey 3D Clay** — Surge #2's explosive macro splash, tearing sheets, crystalline droplets, cellular foam mounds, and porous volcanic basalt sculpted in tactile matte neutral grey clay (high readability & strong droplet/foam micro-contrast!).
     * `F450–F689` (0:15.0–0:23.0, 240F): **Instant 1-frame hard cut straight back to Pure Photoreal Beauty** — Surge #2 receding into lacy cellular foam & dripping rock, followed by **Macro Surge #3** smashing across the lens plane with rich shallow refraction, caustics, and mid-air droplets.
     * `F690–F779` (0:23.0–0:26.0, 90F): **Brief punchy 2nd instant 1-frame hard cut to Pure Opaque Matte-Grey 3D Clay** — capturing the intricate receding sheet, dripping beads, and cellular foam drainage in clay.
     * `F780–F899` (0:26.0–0:30.0, 120F): **Instant 1-frame hard cut straight back to Pure Photoreal Beauty** — glistening wet-basalt macro finale with gentle lingering swell, dripping rock meniscus, and fading micro-bubbles.
   - **100% 1-to-1 Geometry Identity**: Beauty and Clay MUST read the exact same cached frame geometry and produce identical geometry signatures (`geom_sig`) for every frame! Zero dissolves, wipes, blends, or cyan masks.

[…]
```

## 第3版: 水面下の白い石

検査の途中でオーナーが足した要望と、それを受けた指示です。

```text
[…]

The user specifically requested:
   > 「水面下に白い石もあった方が水の透け感が感じられるよね / ちょっと取り入れてよ」

[…]

   - **Submerged pale/white/light-grey coastal pebbles & cobbles on the shallow seabed**:
     * Specify exact placement in the shallow underwater pockets & channel floor (1–6 cm macro scale, rounded quartz/bleached coastal pebbles nestled alongside the dark volcanic basalt ledges — NOT copying the reference camera/layout, keeping our own dramatic volcanic basalt shoreline!).
     * Specify how refracted rays in `[…]` reveal the submerged pale stones with Snell refraction distortion, dancing underwater caustics on the white pebbles, and smooth Beer-Lambert emerald-turquoise depth absorption so water translucency is unmistakable!
     * Specify how the submerged pebble geometry is shared by BOTH Beauty and Clay passes (and included in `geom_sig`) so Beauty<->Clay remains 100% 1-to-1 geometrically identical!
   - **Cohesive floating bubble-raft / lacy wet-foam clusters** (inspired by […]):
     * Specify how to open up clearer emerald-turquoise water windows between organic multi-scale cohesive foam/bubble-raft clusters so the refracted pale seabed stones peek through cleanly while keeping rich macro splash foam!

[…]
```

## 第3版: 完成後の修正

一度完成した動画が最終検査で不合格になり、描画だけを直したときの依頼です。

```text
[…]

FIX 1 — Eliminate the lower-left simulation box boundary artifact (CRITICAL FAIL reason):
- Currently, at 4K x ~1310-2100, y ~1860-2160, the camera sees the front wall of the fluid simulation domain and its 4.27 mm water heightfield cells:
  * F525-F558 (17.5-18.6s): flickering bright straight bar up to ~750 px long, dark grid squares, white reflection streaks.
  * F605-F655 (20.2-21.9s): flat vertical cross-section of water looking like a pale cyan-green plane.
  * F265-F282, F342-F362, F438-F454 (and faintly in F270 keyvisual): thin straight line and corner.
- Diagnose the exact root cause in […] (how rays hit the front boundary of the fluid grid / SDF / heightfield).
- Implement a physically seamless, clean fix so that across ALL frames (especially F265-F282, F342-F362, F438-F454, F525-F558, F605-F655) in BOTH Beauty and Clay:
  * Zero straight bar ([…] detects 0 frames with bar >= 120 px).
  * Zero dark grid cells / checkerboard along the domain edge.
  * Zero vertical flat water cross-section plane.
  * No unnatural pop-in, hard mask seam, or broken refraction.
  * For instance, extending/extrapolating the water surface seamlessly beyond the front sim domain edge (clamping/mirroring/fading height & slope smoothly outside the domain, and/or suppressing vertical domain-wall hits so rays never strike a vertical cut wall of the fluid box, and if needed complementing with natural foreground basalt). Choose the cleanest physically consistent solution!

FIX 2 — Make the 30 submerged coastal pebbles genuinely read as pale/white natural coastal stones:
- Currently, in F270 and F780 through clear water, the 30 submerged stones have mean RGB around (68, 128, 127) and (54, 116, 114) (hue ~178 deg emerald-cyan) because Beer-Lambert red absorption (44.7 m^-1) heavily absorbs red light, swallowing the white/pale stones into emerald.
- Adjust the submerged stone shading / Beer-Lambert attenuation on pebble hits (or gentle red-channel preservation / brighter natural white-to-warm-grey limestone/quartz coastal pebble albedo & diffuse bounce) so that:
  * The 30 submerged stones clearly read as pale/white natural coastal stones under clear translucent emerald water (e.g., visibly pale/white-neutral rather than saturated 178 deg emerald — higher R relative to G/B, much lower saturation, clearly lighter/whiter than the emerald water and dark basalt).
  * The surrounding water and submerged basalt STILL keep the rich translucent emerald coastal character (not turning grey/muddy).
  * Shallow-water dark-olive pixel count remains strictly 0.
  * Wet basalt shimmer remains suppressed.

[…]
```
