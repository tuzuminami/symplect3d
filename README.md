<h1 align="center">symplect3d</h1>

<p align="center"><i>Mathematics as Truth. Motion as Art.</i></p>

<p align="center"><a href="#cover-film"><picture>
  <source type="image/webp" srcset="docs/images/cover-film.webp">
  <img src="docs/images/cover-film.jpg" width="100%" alt="A wave breaking over black, sparkling rocks on a rocky coast.">
</picture></a></p>

<h3 align="center"><a href="#cover-film">▶ Watch the cover film — 15 seconds, with sound</a></h3>

<a id="cover-film"></a>

https://github.com/user-attachments/assets/f676bf66-6932-4edc-9169-6775276110dd

<p align="center"><sub>Cover film: the same rocky coast, painted as Beauty and as Clay.</sub></p>

<h3 align="center">3D you can enjoy without an NVIDIA GPU</h3>

<p align="center">symplect3d draws pictures and films from formulas alone, with an ordinary processor.<br>Every picture comes as a pair: the finished image and the plain clay model underneath it.</p>

<p align="center"><b>English</b> · <a href="README.ja.md">日本語</a> · <a href="README.zh-CN.md">简体中文</a><br><br>
<a href="https://github.com/tuzuminami/symplect3d/actions/workflows/checks.yml"><img src="https://github.com/tuzuminami/symplect3d/actions/workflows/checks.yml/badge.svg" alt="Checks"></a></p>

**New here?** Just keep reading, or go straight to [your first picture](#draw-your-first-picture).<br>**Want the details?** The [guide](docs/guide.md) has every command, the math with the code behind it, and the measurements.

## Pick your first command

Run these in a clone of the repository ([how to get one](#draw-your-first-picture)). Pictures go to `out/`.

| You want to | Run |
| --- | --- |
| See how one picture is made, stage by stage | `cargo run --release --example render_stages` |
| Draw a built-in scene as Beauty and Clay | `cargo run --release -- render --scene pole --samples 4 --out out/pole` |
| Watch a water balloon burst | `cargo run --release --example water_balloon -- --scene burst 960 540 4 out/balloon` |
| See a slug and the trail it leaves | `cargo run --release --example garden_slug -- 1 960 540 4 out/slug` |
| Try a lens with depth of field, bloom and HDR files | `cargo run --release --example lens_and_light` |
| Learn how long a render takes on your computer | `cargo run --release -- benchmark` |

## One calculation, two pictures

<p><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/versus.jpg">
  <img src="docs/images/versus.webp" width="100%" alt="A rocky coast. A line sweeps across the picture, with the finished image on its left and the same frame as gray clay on its right.">
</picture></p>

On the left is **Beauty**, the finished picture. On the right is **Clay**, the same moment with color and material taken away. The engine works out what is visible only once and paints that result twice, so the two outlines never drift apart. If a picture looks wrong, Clay tells you whether the shape or the paint is to blame.

## Water, ice, snow, stone

<p align="center">
  <img src="docs/images/gallery/11-waterfall.jpg" width="98.5%" alt="A small waterfall over mossy stones, built like a garden model on a wooden base.">
  <img src="docs/images/gallery/04-shampoo.jpg" width="49%" alt="Shampoo foam and drops running down green tiles.">
  <img src="docs/images/gallery/05-rocks.jpg" width="49%" alt="A boulder rolling down a dusty slope of stones.">
  <img src="docs/images/gallery/02-coast.jpg" width="32.3%" alt="A rocky coast with sea stacks under heavy clouds.">
  <img src="docs/images/gallery/03-tropical.jpg" width="32.3%" alt="Clear shallow water over white sand with a starfish.">
  <img src="docs/images/gallery/07-glacier.jpg" width="32.3%" alt="Ice falling from a glacier front into the sea.">
  <img src="docs/images/gallery/06-avalanche.jpg" width="49%" alt="An avalanche of powder snow running between trees.">
  <img src="docs/images/gallery/01-shoreline.jpg" width="49%" alt="Foam drawing lace patterns on wet sand.">
  <br><sub>Waterfall · foam and drops · rolling rocks · coast · clear shallows · glacier · avalanche · shoreline</sub>
</p>

Eight samples built on top of symplect3d. The engine drew the frames, found what is visible, wrote the files and checked them. Much of the look and motion of the materials was written for each sample, and **that code is not in this repository**.

Browse [ten stills and the surviving requests](prompts/README.md) or try [14 copy-ready prompt recipes](prompts/recipes.md), including bursting water balloons, a garden slug and a [slug on a rainy deck](prompts/recipes.md#slug-on-a-rainy-deck).

## How a picture comes together

<p><picture>
  <source media="(max-width: 600px)" srcset="docs/images/stages-narrow.jpg">
  <img src="docs/images/stages.jpg" width="100%" alt="One picture of a stone ring in water, split into seven strips: distance, steps, depth, normal, clay, light and beauty.">
</picture></p>

A ring of stone standing in water, cut into the seven stages of its making. Everything here is in this repository, and [one command](#draw-your-first-picture) draws all seven.

1. **Distance.** Every point in space knows how far it is to the nearest surface.
2. **Steps.** A line of sight walks forward by that distance until it touches something. Bright means many steps.
3. **Depth.** How far each line of sight had to go.
4. **Normal.** Which way the surface faces, shown as a color.
5. **Clay.** The shape in plain gray light.
6. **Light.** Material, sun, sky and shadow. The brightest parts are still cut off.
7. **Beauty.** The brightness is eased into what a screen can show.

The pictures and their motion were imagined and put together by the owner and AI agents. By the owner's account, the first request went to GrokBot, to be implemented by GPT-6.3-Astra in Codex. Astra and Claude Opus soon rewrote it to suit GrokBot's virtual machine, and the work went on from there. [How it started](prompts/origin/README.md) has the longer story.

## Pictures you can draw from this repository

Unlike the eight samples above, **every picture here can be drawn with an example in this repository**. Run the commands in the folder you got in [Draw your first picture](#draw-your-first-picture). The images appear under the given `out/` folder.

### A sea to the horizon

<p><img src="docs/images/examples/open-sea.jpg" width="100%" alt="A blue sea reaching the horizon. The sky is bright on the far right, and the waves reflect that light."></p>

Waves of different sizes add up to the surface. Waves too small to show in a far pixel are left out, which keeps the distance from flickering.

```bash
cargo run --release --example open_sea -- 1 1280 720 8 out/open_sea
```

### A clear shallow pool

<p align="center">
  <img src="docs/images/examples/clear-water.jpg" width="100%" alt="A clear shallow pool seen from above. Red-and-white posts look bent at the surface, a net of light moves over the sand floor, and there are rocks and a sand bank.">
  <img src="docs/images/examples/clear-water-clay.jpg" width="49%" alt="The Clay of the same pool. The surface is opaque grey, so only the shape of the waves shows.">
  <img src="docs/images/examples/clear-water-below.jpg" width="49%" alt="Clay below the water: the posts, rocks and the pattern of light on the floor, drawn in grey.">
</p>

Light and sight bend where they enter the water, and the floor gets a net of light. Bottom left is the Clay of the surface itself; bottom right is the Clay of what you see through it.

```bash
cargo run --release --example clear_water -- 1280 720 16 out/clear_water
```

### A cloud on the ground

<p><img src="docs/images/examples/ground-cloud.jpg" width="100%" alt="An orange ring, a grey pillar and a blue ball standing in a low white cloud."></p>

The cloud is a density stored in a fine grid. The objects cast shadows on the cloud, and the cloud casts shadows on the ground.

```bash
cargo run --release --example ground_cloud -- 1280 720 8 out/ground_cloud
```

### Rocks rolling down a slope

<p><picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/examples/rolling-rocks.jpg">
  <img src="docs/images/examples/rolling-rocks.webp" width="100%" alt="A short animation of large and small rocks rolling down an earth slope.">
</picture></p>

Rocks of different sizes collide as they roll and finally come to rest. The command draws one frame of the sequence.

```bash
cargo run --release --example rolling_rocks -- 120 120 1 1280 720 out/rolling_rocks
```

### A slope of boulders

<p><img src="docs/images/examples/boulder-field.jpg" width="100%" alt="A wide slope covered with grey and brown boulders of many sizes, fading into haze toward the horizon."></p>

A few rock shapes are placed tens of thousands of times. A tree of boxes finds the triangle that each line of sight meets first.

```bash
cargo run --release --example boulder_field -- 1280 720 16 out/boulder_field
```

### Lather on a tiled wall

<p><img src="docs/images/examples/lather.jpg" width="100%" alt="Heaps of white lather made of countless small bubbles on a teal tiled wall with drops of water."></p>

Each bubble moves on its own while the heap slides down the wall. The colors on the films come from interference of light.

```bash
cargo run --release --example lather -- 1 1280 720 16 out/lather
```

### Motion blur

<p><img src="docs/images/examples/motion-blur.jpg" width="100%" alt="A comparison in four panels. Top left has no blur, top right a grainy blur, bottom left discs split into a few copies, bottom right a smooth blur."></p>

From the top left: no blur, a random time for every ray, then one moment per sample with 4 and with 16 samples. The engine’s `--shutter` works like the bottom row: there is no grain, but a fast object splits into as many copies as there are samples.

```bash
cargo run --release --example motion_blur -- out/motion_blur
```

### A shishi-odoshi

<p><img src="docs/images/examples/shishi-odoshi.jpg" width="100%" alt="A shishi-odoshi on grass: water pours into a bamboo tube beside a stone basin and a rock."></p>

The command draws the frame with the strongest outflow and also writes the knocks as a WAV file.

```bash
cargo run --release --example shishi_odoshi -- 20 1280 720 4 out/shishi_odoshi
```

## The ideas behind the pictures

No formulas here, only the pictures. The curves and shapes are drawn from what the engine really computes. Each link leads to the math and to the lines of code.

### Walking by circles

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/march-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/march-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/march-dark.svg">
  <img src="docs/images/plates/march-light.svg" width="100%" alt="Side view of two rays leaving one eye. Circles along each ray show how far it may safely go. One ray shrinks its steps down to a rock and hits it, the other passes under a bar and misses.">
</picture></p>

Each circle is a safe distance: nothing is inside it. Step to its edge, ask again, and you reach the surface without ever passing through it.<br>[See the math →](docs/guide.md#42-distance-fields-and-sphere-tracing)

### Shapes that melt together

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/union-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/union-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/union-dark.svg">
  <img src="docs/images/plates/union-light.svg" width="100%" alt="Two discs joined with three values of k. At 0 they stay apart, at 0.5 a thin neck appears, at 1.0 they melt into one body. Dashed lines mark the original discs.">
</picture></p>

Put two shapes near each other and they join like drops of water. One number decides how eagerly.<br>[See the math →](docs/guide.md#43-smooth-union)

### Clouds out of noise

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/clouds-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/clouds-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/clouds-dark.svg">
  <img src="docs/images/plates/clouds-light.svg" width="100%" alt="Four steps from noise to a cloud: plain noise, noise faded out at the top and bottom of the layer, the part above a threshold, and the same part with its edges eaten away by finer noise.">
</picture></p>

Start with random blotches, keep only the thick parts, then nibble at the edges with finer blotches. What remains looks like a cloud.<br>[See the math →](docs/guide.md#45-noise-and-clouds)

### A sea made by adding

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/waves-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/waves-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/waves-dark.svg">
  <img src="docs/images/plates/waves-light.svg" width="100%" alt="A long swell, a shorter crossing swell and small ripples add up to one water surface. Foam appears near the crests.">
</picture></p>

A long swell, a shorter one crossing it, and small ripples. Add the three and you have a water surface.<br>[See the math →](docs/guide.md#46-waves)

### Motion that does not run away

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/phase-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/phase-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/phase-dark.svg">
  <img src="docs/images/plates/phase-light.svg" width="100%" alt="A swinging weight drawn as position against speed. The explicit Euler method spirals outward and its energy grows about tenfold in 60 steps. The semi-implicit method of the engine stays on a closed loop and its energy only wobbles.">
</picture></p>

A computer moves things in small steps, and small errors pile up. Move with the old speed and a swinging weight gains energy forever. Update the speed first and it keeps swinging. The second way is called *symplectic*, a word echoed in the name symplect3d. The blue ring shows how the engine moves its particles. The orange spiral is there only for comparison.<br>[See the math →](docs/guide.md#47-the-integrator-and-the-name)

### Cloth is a net

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/cloth-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/cloth-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/cloth-dark.svg">
  <img src="docs/images/plates/cloth-light.svg" width="100%" alt="Three moments of a linen sheet falling on a ball: flat, folding over it, and hanging in folds.">
</picture></p>

Let a net of threads fall a little, pull every thread back to its length, repeat. Folds appear by themselves.<br>[See the math →](docs/guide.md#48-cloth-and-threads)

### A bamboo fountain you can hear

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/shishi-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/shishi-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/shishi-dark.svg">
  <img src="docs/images/plates/shishi-light.svg" width="100%" alt="A bamboo tube fills, tips and knocks on a stone. Below, its tilt over 28 seconds and the sound of each knock, computed by the same simulation.">
</picture></p>

A shishi-odoshi is a bamboo tube that fills with water, tips over and knocks on a stone. Its tilt and its sound come from the same calculation, so the knock arrives when the bamboo does.<br>[See the math →](docs/guide.md#410-shishi-odoshi)

### From a scene to a film

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/plates/pipeline-narrow-dark.svg"><source media="(max-width: 600px)" srcset="docs/images/plates/pipeline-narrow-light.svg"><source media="(prefers-color-scheme: dark)" srcset="docs/images/plates/pipeline-dark.svg">
  <img src="docs/images/plates/pipeline-light.svg" width="100%" alt="Flow from Scene to Fields to One hit, which splits into Beauty and Clay, joins again at QA and ends as Film. Each stop names its source file.">
</picture></p>

A scene is described by formulas. Lines of sight find what is visible, once. Beauty and Clay are painted from that, a check compares the two, and the frames become a film.

The guide also draws [soft shadows](docs/guide.md#44-soft-shadows), [light under the skin](docs/guide.md#49-light-under-the-skin), the [tone curve](docs/guide.md#411-tone-curve) and [dither](docs/guide.md#412-dither).

## Draw your first picture

**You need** [Rust](https://rustup.rs/) 1.85 or newer, with the C linker its installer asks for, and [Git](https://git-scm.com/). A graphics card is not needed.<br>
**Type** these three lines in a terminal. The first run also downloads and builds the libraries.

```bash
git clone https://github.com/tuzuminami/symplect3d.git
cd symplect3d
cargo run --release --example render_stages
```

**You get** seven pictures in `out/render_stages/`. These are `7_beauty.png` and `5_clay.png`. The text printed at the end is the check report, and `"pass": true` means the pair matches.

<p align="center">
  <img src="docs/images/stage-beauty.jpg" width="49%" alt="A ring of stone in calm water under a pink evening sky.">
  <img src="docs/images/stage-clay.jpg" width="49%" alt="The same ring in plain gray.">
</p>

Next, try one of the two built-in scenes, an evening sky with a power pole:

```bash
cargo run --release -- render --scene pole --samples 4 --out out/pole
```

`out/pole/` now holds a Beauty and a Clay image. Use `--scene shore` for a snowy beach. The [guide](docs/guide.md#3-installation--quick-start) continues from here with films, sound and checks.

### New in version 0.3.0

- **More to draw.** Examples for water balloons that burst (`water_balloon`), a slug on its mucus (`garden_slug`) and a lens at night (`lens_and_light`). `saved_states` keeps a simulation in files, so that frames can be drawn in any order.
- **More from the command line.** `symplect3d info`, `benchmark` and `autotune` describe and time your computer, `render --threads` sets the number of threads, and `--errors json` reports errors to programs.
- **Long films and reviews.** [Distributed rendering](docs/distributed-rendering.md) splits a sequence over machines that share a folder. `scripts/review_sheet.py` puts frames side by side for review, and `scripts/pgo.py` can build a somewhat faster binary for your machine.

The Beauty images of the built-in scenes look different from those of 0.2.0, because highlights and soft shadows were corrected. The [changelog](CHANGELOG.md) lists every change with its limits.

## Works by the owner

Eight works by the owner. **None of them is output of the built-in scenes**, which are much simpler. The snowy shore and the evening sky were made with a separate renderer of the owner's own. The color and gray pictures here show different frames.

<p align="center">
  <img src="docs/images/work-winter-shore.jpg" width="98.5%" alt="Waves reaching a snowy beach below mountains.">
  <img src="docs/images/work-snow-edge.jpg" width="49%" alt="The melting edge of snow on wet sand in low sun.">
  <img src="docs/images/work-evening.jpg" width="49%" alt="A power pole and wires in front of orange and violet clouds.">
  <img src="docs/images/work-winter-shore-clay.jpg" width="32.3%" alt="The snowy shore in gray clay.">
  <img src="docs/images/work-snow-edge-clay.jpg" width="32.3%" alt="The edge of the snow in gray clay.">
  <img src="docs/images/work-evening-clay.jpg" width="32.3%" alt="The power pole and clouds in gray clay.">
</p>

<p align="center">
  <img src="docs/images/work-breaker.jpg" width="49%" alt="Spray bursting over dark wet rocks.">
  <img src="docs/images/work-breaker-clay.jpg" width="49%" alt="The same frame of spray and rocks in gray clay.">
</p>

Waves on rocks, one frame in Beauty and Clay. A work by the owner, made with GrokBot. [Prompts for these works](prompts/owner-works/README.md) are available, with templates for a [rocky shore](prompts/templates/rocky-shore.md) and a [sandy beach](prompts/templates/sandy-beach.md).

## What it cannot do yet

- **Water that breaks.** The sea is a moving surface made of formulas. It draws no breaking wave, no spray and no foam. The `lather` example has separate bubbles, but the sea does not use them.
- **Flowing water.** The fluid simulation covers air moving in a box and the grains it carries. It does not solve water that flows and splashes. The `liquid_threads` example covers only drops and thin threads.
- **Breaking rock.** The rigid bodies roll and collide. Rocks do not crack or crumble, and holding a stack perfectly still is not a goal.
- **Other people's models.** It does not load 3D model or scene files such as glTF, OBJ or USD, or photo textures. Shapes are written in Rust. Light can come from outside: in your own scenes, `envmap::EnvMap` reads an HDRI environment map from a Radiance `.hdr` or OpenEXR file.
- **Drawing on a GPU.** Pictures are drawn by the processor. The optional GPU part only moves particles and computes noise.

Refraction in water, the sea, clouds and smoke, air flow, rocks, meshes of triangles, cloth, threads and ropes, leaves, skin, soap films, lather, drops, water balloons, a slug and the bamboo fountain are parts for your own scenes, and each has an example program. A path tracer, environment maps, a new material model, adaptive sampling and a denoiser are parts of the library without an example of their own. The two built-in scenes use none of these.

## Take part

Issues and pull requests are welcome, also those made with AI. [CONTRIBUTING.md](CONTRIBUTING.md) lists the checks to run, [AGENTS.md](AGENTS.md) and the [agent workflow](docs/agent-workflow.md) describe how to work with AI agents, and [Releases](https://github.com/tuzuminami/symplect3d/releases) lists what changed. symplect3d is free to use under the [MIT License](LICENSE).
