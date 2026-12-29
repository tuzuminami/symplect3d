# Reproducible prompt recipes

English | [日本語](recipes.ja.md) | [简体中文](recipes.zh-CN.md) | [Gallery](README.md)

Copy one text block into a coding agent with access to this checkout. Each **reproducible prompt recipe** is a new brief. The [gallery and original requests](README.md) document what was actually asked. Recipes for the owner's own films, including a [rocky shore](owner-works/README.md#waves-on-rocks) and a [sandy beach](owner-works/README.md#surf-edge), are in [owner-works](owner-works/README.md). "Waves on rocks" there is separate from 02. For the installation on a Mac, a scene crate and the MP4, see [setup on macOS](setup-macos.md).

The ten films behind the gallery stills were rendered at 3840×2160 and 30 fps. The recipes keep their frame counts. Only stills were made for **09**. Its 90 frames and the lengths for the two Rust examples are suggested trials. [Slug on a rainy deck](#slug-on-a-rainy-deck) follows a separate 15-second film at 1920×1080 and 24 fps. The links below point to building blocks in this checkout. The films used custom scene code, so expect a new interpretation.

- [01 Shoreline close-up](#01-shoreline-close-up) · [02 Rocky coast](#02-rocky-coast) · [03 Tropical shallows](#03-tropical-shallows) · [04 Shampoo foam and drops](#04-shampoo-foam-and-drops)
- [05 Rolling rocks](#05-rolling-rocks) · [06 Powder avalanche](#06-powder-avalanche) · [07 Glacier calving](#07-glacier-calving) · [08 Falling silk](#08-falling-silk)
- [09 Windblown leaves](#09-windblown-leaves) · [10 Translucent skin and wax](#10-translucent-skin-and-wax) · [11 Garden waterfall](#11-garden-waterfall)
- [Bursting water balloons](#bursting-water-balloons) · [Garden slug](#garden-slug) · [Slug on a rainy deck](#slug-on-a-rainy-deck)

## Make it your own

Append this to a recipe. Keep just one change per take and compare the same moment.

```text
Keep the scale, seed and timing. Change the camera to [height, angle and path],
the light to [direction and size], the material to [roughness or thickness]
and the motion to [one force or initial speed]. Compare [event] side by side
with the first take. Report what changed and what you could not verify.
```

## 01 Shoreline close-up

```text
Film “Shoreline close-up” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/clear_water.rs.
Look into a low sun from 33 cm above the beach. Let a sheet of water climb the
slope, pause and drain through lace-like foam. Compare water level with individual
grain heights. Leave exposed sand dark and glossy until it dries.
At maximum reach and on retreat, inspect the same patch at 1:1. Grains must stay put
as the film breaks into channels. Fix sliding foam or a straight cutoff.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The last wet grains reveal the slope. Use `refraction` for the view through the film and build the moving wet edge and foam in the scene.

[clear_water.rs](../examples/clear_water.rs)

**Try this** Lower the lens to shell height and watch the flow split around one shell.

## 02 Rocky coast

```text
Film “Rocky coast” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/open_sea.rs and examples/boulder_field.rs.
Track slowly at 11 m above the sea. Layer wet foreground rocks, sea stacks and hazy
cliffs. Let cloud shadows cross the low light from the right. Use Sea for the swell.
Add local breaking crests and spray only where a crest meets rock, then let gravity
bend the spray down.
Play the shot and step through the hardest hit at 1:1. Reject a spherical blast,
spray before contact or a sparkling horizon.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** Fixed rocks make the timing legible. `sea::Sea` and `heightmap` give open water. The breakers and spray are scene effects, and `bvh` can accelerate rock intersections.

[open_sea.rs](../examples/open_sea.rs) · [boulder_field.rs](../examples/boulder_field.rs)

**Try this** Keep the wave timing and move the sun behind the stacks to silhouette the spray.

## 03 Tropical shallows

```text
Film “Tropical shallows” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/clear_water.rs.
Frame a starfish on rippled white sand from eye level in bright sun. Keep a strip of
horizon. Refract the view through small waves, attenuate red with distance through
water and focus sunlight onto the bed through the same moving surface.
Open Beauty, opaque surface Clay and a separate view of the bed. Scrub past the
starfish. Fix caustics painted onto the sand, drifting objects or glare that hides
the shallows.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The starfish anchors the moving light. `refraction::ClearMedium` handles the view and `caustics` follows sunlight. The example writes `clay_behind.png` for the hidden geometry.

[clear_water.rs](../examples/clear_water.rs)

**Try this** Replace the starfish with a pale shell and lower the sun until its shadow crosses a bright line.

## 04 Shampoo foam and drops

```text
Film “Shampoo foam and drops” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to examples/lather.rs
and examples/liquid_threads.rs.
Fill a macro shot with green glazed tiles and a rounded lower lip. No people.
Reflect a broad window in heaps of mixed-size bubbles with faint interference
colours. Drain liquid into a thread that necks and breaks at the lip. Advance 1/240
s per image for 8× slow motion under normal gravity.
Step through detachment at 1:1. Check that the neck narrows before release and the
drop accelerates afterwards. Fix popping bubbles or a drop that jumps across the
edge.
Check a 640×360 preview first. Deliver a 312-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The tile edge separates sliding from free fall. Combine the thin films in `foam` with a hanging column in `drip`. Supply the flow between them in the scene.

[lather.rs](../examples/lather.rs) · [liquid_threads.rs](../examples/liquid_threads.rs)

**Try this** Swap the green glaze for dark glass and keep the window reflection narrow enough to see the neck.

## 05 Rolling rocks

```text
Film “Rolling rocks” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/rolling_rocks.rs and examples/boulder_field.rs.
Look across a scree slope in raking sun. Follow a large chipped boulder past smaller
stones, keeping its shadow in frame. Give convex rocks different masses and
frictional contacts. Start them in motion, let them collide and settle, and emit
dust only at impacts. Lock cracks to each rotating rock.
Step through the first bounce and the last roll. Fix floating shadows, ground
penetration, sliding cracks or dust that starts before contact.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** A visible chip reveals spin even in dust. `rigid::RigidWorld` handles contact. Use `bvh` for detailed rock meshes and add the dust separately.

[rolling_rocks.rs](../examples/rolling_rocks.rs) · [boulder_field.rs](../examples/boulder_field.rs)

**Try this** Lock the camera and change only friction to compare stopping distances on the same slope.

## 06 Powder avalanche

```text
Film “Powder avalanche” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/powder_slope.rs and examples/ground_cloud.rs.
Frame a wide snow slope between two stands of conifers. Use blue shadows and low
side light to separate white billows. Open a crown crack, release slabs under
gravity along the slope and feed powder into the air where they crumble. Keep the
trees fixed for scale.
Play from the first crack until the front passes a chosen tree. Inspect that
crossing at 1:1. Fix powder before release, clipped white lobes or trees visible
through dense snow.
Check a 640×360 preview first. Deliver a 330-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The tree gives both a clock and a depth check. Build the slab release, use `fluid::FluidGrid` for air and grains, then `medium` to shade the cloud. The slope example draws diagnostic sections.

[powder_slope.rs](../examples/powder_slope.rs) · [ground_cloud.rs](../examples/ground_cloud.rs)

**Try this** Change the crosswind and compare when each side of the front reaches the tree line.

## 07 Glacier calving

```text
Film “Glacier calving” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/rolling_rocks.rs and examples/open_sea.rs.
From 250 m offshore, hold the ice front and waterline in one shot. Catch white
facets and deep blue fissures in side light. Set a scale in metres, split a slab
into blocks and let them fall at 9.81 m/s² until impact. Only then launch spray and
a spreading wave.
Step through release and entry. Measure the free fall against the chosen scale.
Inspect the opening at 1:1 for square holes and check that the wave starts where the
ice enters.
Check a 640×360 preview first. Deliver a 330-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The waterline ties the fall to its aftermath. `rigid` can move pre-cut pieces and `sea` provides the background. Add fracture, splash and wave propagation yourself.

[rolling_rocks.rs](../examples/rolling_rocks.rs) · [open_sea.rs](../examples/open_sea.rs)

**Try this** Move closer to a single fracture while keeping its reflection and impact point in frame.

## 08 Falling silk

```text
Film “Falling silk” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/cloth_drape.rs and examples/smooth_cloth.rs.
Frame four equal spheres above a chequered floor. Drop silk, linen, wool and wet
cotton from equal heights in the same gust. Use a low side light to trace narrow
highlights down the red silk and broad shadows on the wool. Resolve fabric contact
with each sphere and the floor.
Inspect first contact and the settled hems in Beauty and Clay at 1:1. Fix sawtooth
shadows, visible floor through unbroken cloth or a hem that penetrates the ball.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** Matched supports isolate the fabric response. Use `cloth` and `field::WindField` for motion. `Cloth::refined_mesh` smooths the render mesh. Check collisions on the simulated mesh.

[cloth_drape.rs](../examples/cloth_drape.rs) · [smooth_cloth.rs](../examples/smooth_cloth.rs)

**Try this** Crop to one sphere and repeat with half the gust speed, keeping fabric and light fixed.

## 09 Windblown leaves

```text
Film “Windblown leaves” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/typhoon_leaves.rs and examples/autumn_leaves.rs.
Aim across a post in a gale. Backlight red maple, green camphor and slender bamboo
leaves against a grey sky. Give them different area densities and drag. Drive their
rotation with a shared gust and handle contact with the post. Save intermediate
frames as well as the last.
Track one of each shape across the post at normal speed and frame by frame. Correct
tunnelling, synchronized flips and outlines that sparkle when seen edge-on.
Check a 640×360 preview first. Deliver a 90-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The post exposes skipped collisions. `leaf` and `field::WindField` drive flight. Borrow veins and translucency from `foliage`. The wind example renders only its final state.

[typhoon_leaves.rs](../examples/typhoon_leaves.rs) · [autumn_leaves.rs](../examples/autumn_leaves.rs)

**Try this** Turn the gust into a lull midway and compare how long each leaf stays airborne.

## 10 Translucent skin and wax

```text
Film “Translucent skin and wax” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/skin_fingers.rs.
Lock the camera on abstract finger shapes and matching wax samples against neutral
grey. Include thin webs and thick cores. Sweep a single light from the side to
behind them at fixed exposure. Use thickness in metres and separate scattering and
absorption values for each material.
Compare side-lit and backlit crops at 1:1. Thin edges should glow more than the
cores while Clay silhouettes stay fixed. Reject a flat halo or an entirely opaque
row.
Check a 640×360 preview first. Deliver a 300-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** Equal thickness makes the comparison meaningful. Start with `subsurface::Skin` and define wax with `subsurface::Layer`. The example supplies the skin study.

[skin_fingers.rs](../examples/skin_fingers.rs)

**Try this** Hold the light behind the row and vary only wax thickness in three steps.

## 11 Garden waterfall

```text
Film “Garden waterfall” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/clear_water.rs and examples/open_water.rs.
Show the wooden base, mossy ledge and pool of a miniature garden in three-quarter
view. Rake soft light across wet rocks. Build a particle stream with gravity and
rock contact, reconstruct a sheet from the particles and drive pool ripples and
drifting foam from impacts.
Play the whole fall, then step through the lip and landing at 1:1. Fix uphill flow,
gaps between sheet and pool, or circular ripples arriving before impact.
Check a 640×360 preview first. Deliver a 150-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** One impact drives three visible effects. The original used a custom particle solver. Use `refraction` for clear water and `field::WaveField` as a surface reference. `fluid::FluidGrid` models air and grains.

[clear_water.rs](../examples/clear_water.rs) · [open_water.rs](../examples/open_water.rs)

**Try this** Split the lip with a stone and look for two distinct impact zones before the ripples meet.

## Bursting water balloons

```text
Film “Bursting water balloons” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/water_balloon.rs.
Frame two rubber balloons and their shadows on a tiled floor under a broad side
light. Drop the blue one low enough to rebound and the red one from higher up.
Preserve water volume until the membrane exceeds its break stretch. Advance 1/240 s
per image. Carry the released points forward as projectiles.
Step through maximum squash, rebound and rupture. Check for floor penetration and
premature leaks. Compare the sum of released volumes with the fill volume and report
the difference.
Check a 640×360 preview first. Deliver a 120-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** The blue rebound is a control for the red rupture. `balloon::Balloon` supplies the membrane and `water_points` supplies the released water. The example approximates its subsequent motion.

[water_balloon.rs](../examples/water_balloon.rs)

**Try this** Keep the heights fixed and change only the red membrane’s break stretch to find the first rebound.

Quick check from the repository root

```bash
cargo run --release --locked --example water_balloon -- --scene burst 320 180 1 out/balloon
```

## Garden slug

```text
Film “Garden slug” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/garden_slug.rs.
Hold a low macro view along a damp, uneven stone. Use slanting light to separate
mottled skin, tentacles and a glossy trail. Send contraction waves from tail to
head. Let mucus adhesion and flow set the speed. Guide a shallow turn and deposit
mucus on the stone along the path.
Compare the first and last frames and step through the turn. Check foot contact and
a continuous trail fixed to the stone. Report speed and compare deposited volume
with the film total.
Check a 640×360 preview first. Deliver a 180-frame Beauty MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.
```

**Why it works** A glint left behind reveals even slow travel. `slug::Slug` drives the foot and `slug::TrailPatch` supplies thickness to `film::Film`. The example accumulates the trail without evolving the film.

[garden_slug.rs](../examples/garden_slug.rs)

**Try this** Keep the gait fixed and rotate the light across the trail until its edge catches the reflection.

Quick check from the repository root

```bash
cargo run --release --locked --example garden_slug -- 2 320 180 1 out/slug
```

## Slug on a rainy deck

```text
Film “Slug on a rainy deck” as one continuous 15-second close-up.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/garden_slug.rs and examples/clear_water.rs.
Show a slug crawling across a wet wooden deck in the rain. The raindrops, the
running water, the slug’s motion and the splashes must all read clearly.
Use a slug about 62 mm long and three boards with 7 mm gaps. Look from a low angle
with a narrow view and shallow depth of field. Let the camera drift closer.
Drive the slug with slug::Slug and leave a trail. Run water over the boards with
film::Film on a 1 mm grid. Add rain streaks, crown splashes, flying droplets, ring
waves and beads on the skin. So that the flow can be followed, play the water
about 7 times slower than real time, and say that the slug and the water do not
share one clock.
0–3 s: establish the slug, the rain and the trail. A heavy drop lands beside the
head at about 1.6 s and the slug flinches.
3–8 s: the crawl goes on as water drains through the gaps. More heavy drops land
at about 4.6 and 7.4 s.
8–12 s: the camera is closer. Show beads and glints on the skin. A fourth heavy
drop lands at about 10.4 s.
12–15 s: after a last heavy drop at about 13 s, the slug reaches out and moves on.
Compare consecutive frames at full size and play the whole cut. Fix stripes and
speckles in the board gaps, white dots on the floor beside the foot, a white
dotted line along the foot contact and splashes repeated as multiple ghosts.
Check that wood grain does not flicker and that frame brightness stays steady.
Check a 640×360 preview first. Deliver a 360-frame Beauty MP4 at 1920×1080, 24 fps,
6 samples per pixel. Include matching Beauty and Clay PNGs for key moments, the
commands, approximations and any checks you could not run.
```

**Why it works** Heavy drops beside the head give the 15 seconds a rhythm and a reaction to watch. `slug::Slug` and `slug::TrailPatch` supply the crawl and the mucus, `film::Film` the flowing water, `subsurface::Subsurface` the translucent skin, `refraction::ClearMedium` the water optics and `bvh::Bvh` the ray tests. `render::RenderOptions::shutter` adds motion blur. The film exposed objects for 1/144 s and rain streaks for 1/72 s. Wood, crowns, rings, beads, streaks and depth of field are custom scene code. The splashes and rings are procedural, not a fluid simulation. The source of the film is not in this repository.

[garden_slug.rs](../examples/garden_slug.rs) · [clear_water.rs](../examples/clear_water.rs)

**Try this** Keep the rain and the camera fixed and move only the time of the first heavy drop to compare how the flinch reads.
