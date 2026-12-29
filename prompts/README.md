# Prompts behind the samples

English | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

The sample names below open [14 reproducible prompt recipes](recipes.md). These are new briefs. The original requests in the next column are the surviving Japanese texts with omissions marked.

For the request the repository itself started from, see the [abstract version](origin/README.md). It is a short rewrite, not the original text.

## Rocky shore and sandy beach

The owner's own films have their own page: [prompts for the owner's works](owner-works/README.md). Each prompt there holds everything an agent on a Mac needs. To do the steps yourself, or to try a small scene first, see [setup and rendering on macOS](setup-macos.md).

| Picture | Work and recipe | Original request | Template |
|---|---|---|---|
| <img src="../docs/images/work-breaker.jpg" width="240" alt="Spray bursting over dark wet rocks"> | [Rocky shore: Waves on rocks](owner-works/README.md#waves-on-rocks) | [rocky shore](originals/rocky-shore.md) | [template](templates/rocky-shore.md) |
| <img src="../docs/images/work-surf-edge.svg" width="240" alt="A small wave curling over clear shallow water and pebbles"> | [Sandy beach: Surf edge](owner-works/README.md#surf-edge) | [winter shore](originals/winter-shore.md) | [template](templates/sandy-beach.md) |

**Also there** [Snowy coast](owner-works/README.md#snowy-coast) · [Snow and sand](owner-works/README.md#snow-and-sand) · [Sunset waves](owner-works/README.md#sunset-waves) · [Pole and sunset clouds](owner-works/README.md#pole-and-sunset-clouds)

## Pictures and requests

| Picture | Sample and recipe | Original request | Template |
|---|---|---|---|
| <img src="../docs/images/gallery/01-shoreline.jpg" width="240" alt="Shoreline close-up"> | [01 Shoreline close-up](recipes.md#01-shoreline-close-up) | [water](originals/water.md) | [template](templates/shoreline.md) |
| <img src="../docs/images/gallery/02-coast.jpg" width="240" alt="Coast"> | [02 Rocky coast](recipes.md#02-rocky-coast) | [water](originals/water.md) | — |
| <img src="../docs/images/gallery/03-tropical.jpg" width="240" alt="Clear tropical shallows"> | [03 Tropical shallows](recipes.md#03-tropical-shallows) | [water](originals/water.md) | [template](templates/clear-shallows.md) |
| <img src="../docs/images/gallery/04-shampoo.jpg" width="240" alt="Shampoo foam and drops"> | [04 Shampoo foam and drops](recipes.md#04-shampoo-foam-and-drops) | [motion](originals/motion.md) | [template](templates/foam-and-drops.md) |
| <img src="../docs/images/gallery/05-rocks.jpg" width="240" alt="Rolling rocks"> | [05 Rolling rocks](recipes.md#05-rolling-rocks) | [motion](originals/motion.md) | — |
| <img src="../docs/images/gallery/06-avalanche.jpg" width="240" alt="Snow avalanche"> | [06 Powder avalanche](recipes.md#06-powder-avalanche) | [motion](originals/motion.md) | [template](templates/avalanche.md) |
| <img src="../docs/images/gallery/07-glacier.jpg" width="240" alt="Glacier calving"> | [07 Glacier calving](recipes.md#07-glacier-calving) | [water](originals/water.md) | [template](templates/glacier-calving.md) |
| <img src="../docs/images/gallery/08-cloth.jpg" width="240" alt="Falling cloth"> | [08 Falling silk](recipes.md#08-falling-silk) | [solvers](originals/solvers.md) | [template](templates/cloth.md) |
| — | [09 Windblown leaves](recipes.md#09-windblown-leaves) | [solvers](originals/solvers.md) | — |
| <img src="../docs/images/gallery/10-translucent.jpg" width="240" alt="Translucent skin and wax"> | [10 Translucent skin and wax](recipes.md#10-translucent-skin-and-wax) | [solvers](originals/solvers.md) | — |
| <img src="../docs/images/gallery/11-waterfall.jpg" width="240" alt="Waterfall"> | [11 Garden waterfall](recipes.md#11-garden-waterfall) | — | — |

**More recipes from the Rust examples** [Bursting water balloons](recipes.md#bursting-water-balloons) · [Garden slug](recipes.md#garden-slug)

**Recipe from a separate 15-second film** [Slug on a rainy deck](recipes.md#slug-on-a-rainy-deck)

Every original request for these samples also refers to the [common rules](originals/common-rules.md). No request that is kept names the waterfall. It started from the [survey of overlooked uses](originals/waterfall-survey.md), and was made after a question from the owner about such a use. Only stills were made for 09. At 14.6 s per 4K frame, the film would have taken about 73 minutes.

## How to use

For a recipe, copy its text block. For the longer templates with setup commands, follow these steps.

1. Pick a [template](templates/), in [English](templates/shoreline.md) or [Japanese](templates/shoreline.ja.md).
2. Paste everything below the line into your AI agent, and change sizes, subjects and limits as you like.
3. Let it run the set-up commands, look at the images yourself, and ask for changes.

The templates are written from experience. The files in [originals](originals/) are the real requests, in Japanese (those for the owner's works are mostly in English), edited only to remove local paths, assignments, deadlines and the lock procedure. Removed parts are marked `[…]`.

## What made a good request

1. **Fix real sizes and gravity.** The motion request asked for this. The drop in 04 fell at 9,818 mm/s² in a free-fall test, and the slab in 06 slid at 4.43 m/s² on average.
2. **Make the agent open the images and write down what is missing, with a limit.** The common rules asked for this, with at most eight rounds per video. It was not enough on its own: in 02, a spray burst that looked like an explosion was noticed only during the final render, because the eight rounds had not viewed that moment at 1:1. The limit of eight was also exceeded for 05 and 06.
3. **Ask someone who did not make it to review it, without reading the self-reports.** The [review request](originals/review.md) did this. It rated the first cloth video C for sawtooth folds and a see-through floor. The cloth was redrawn, but not reviewed again.
4. **Let the agent build what the engine lacks, and record it.** The videos were completed this way: the water crate alone is 11,784 lines of Rust. The result is not something the engine does by itself.
5. **Demand determinism and tests.** Frames matched across thread counts. A speed-up bug that cut square holes into the glacier was fixed before the final render, and a test was added for it.
6. **Do not trust QA numbers alone.** The count of clipped white was always 0 because tone mapping peaks near 252, so pixels of 250 and above were counted separately. In 03, Clay could not check the seabed because the water surface is opaque in Clay.

What did not work: "the highest material quality" did not guarantee it (10 was rated C, mostly opaque and hard to recognize), 04 and 06 have no motion blur, 05 and 06 kept known artifacts because fixing them exceeded the time limit, and the motion videos (04 to 06) were checked through stills and consecutive frames, not by watching in real time.

## Models

Confirmed in the run records:

| Work | Model | Effort |
|---|---|---|
| 01, 02, 03, 07 (water and ice) | Claude Opus 5.6 | max |
| 04, 05, 06 (motion) | Claude Opus 5.6 | max |
| 11 (waterfall) | Claude Opus 5.6 | max |
| 08, 10 (solvers, including the redraw of 08) | Claude Sonnet 5.5 | medium |
| Independent review | Claude Opus 5.6 | max |

08 and 10 differ in subject as well as model, so do not read their ratings as a difference between models.

## Where the pictures come from

The samples are verification crates that implement `render::Scene` of symplect3d at commit `b95e091` (v0.1.0). Much of the shading and physics, such as water, ice and powder snow, was written in those crates, and **that source is not in this repository**. The same request will not produce the same picture. No human body is drawn, except the abstract fingers in 10. The pictures are 1600 px copies of 4K stills.

## Selected frames

Ratings by the independent review (A: publishable as is, B: one or two visible problems, C: needs a redo):

| Sample | Frame | Review rating |
|---|---|---|
| 01-shoreline | 0 | B |
| 02-coast | 240 | A |
| 03-tropical | 149 | B |
| 04-shampoo | 109 | A |
| 05-rocks | 145 | A |
| 06-avalanche | 190 | B |
| 07-glacier | 170 | B |
| 08-cloth | 149 | C \* |
| 10-translucent | 149 | C |
| 11-waterfall | 112 | A |

\* The rating of 08 is for the version before the redraw.

Works made by the owner with a different renderer are in [owner-works](owner-works/README.md).
