# The request it started from (abstract version)

English | [日本語](README.ja.md) | [简体中文](README.zh-CN.md) | [All prompts](../README.md)

This is **a short rewrite, made for publication,** of the request used when the symplect3d repository was first created. It is not the original text.

## Concept

3D that you can enjoy without an NVIDIA GPU. The motto is "mathematics as truth, motion as art": shapes and motion rest on calculation, and the way they are shown is treated as a work.

## How it came about

This is the owner's account.

- The first request went to GrokBot, which was to have Codex's GPT-6.3-Astra implement it.
- Soon after, Astra and Claude Opus rewrote it to fit the machine (a VM) on GrokBot's side.
- The implementation then moved away from the original idea.

The pictures, motion and sound were imagined and put together by the owner and AI agents. symplect3d is meant to use no live footage, external models or audio material.

## The request (abstract version)

Another person can use it as it is. It describes the original idea. It is not a list of what symplect3d can do today.

```text
Actually produce a 15-second video. Do not stop at a proposal or sample code.
Vertical 4K (2160×3840), 30 fps. No people, text or music.

Subject: a moment on a shore of black rock by a cold sea. A wave comes in, runs between
  the rocks, and foam appears and vanishes. Imagine the composition, motion and materials.

Structure:
  1. Open with a picture that looks like live footage.
  2. While the water keeps moving, peel away: materials, then Clay, then meshes,
     particles and velocity fields, to show the inside.
  3. Return in the reverse order and end on the natural shore.
  Keep shapes, waves, bubble positions and camera continuous across sections.

Bubbles: do not make them one size. Many small ones, few large ones. They are born,
  drift, press on each other, merge and burst.
Rock: relief at large, medium and small scales. Wetness changes over time. Just after the
  water leaves, a thin film stays, runs down and collects in cracks and hollows.
Water: color comes from depth-dependent absorption and scattering and from the bed.
  Refraction bends the bed. Aim close to professional fluid simulation.
Sound: treat the water itself as the music. Tie it to flow, impacts and bubbles.

Method: inspect the machine first and choose an approach. Assume an ordinary computer
  without an NVIDIA GPU. Approximations are fine, but keep cause and effect.
  Fix random seeds so the result can be reproduced.

Checks: open the images yourself, write down the faults, fix them and render again.
  Check consecutive frames for flicker and breaks in time. Do not hide weak materials
  with darkness, blur or grain. Do not pass on self-scores alone.

No shortcuts:
  no warped or zoomed still, no fake fluid of 2D particles, no water that is only a
  scrolling texture, no wireframe unrelated to the 3D data, no upscaled low resolution,
  no obvious loop, no substitute by generative AI video.
  Do not report code that was not run as finished. Do not claim unused technology.
```

## The request and symplect3d today

Checked against the v0.1.3 source and [README.md](../../README.md). There is no record of which request led to which feature.

| Asked for | In the repository now | Not there |
|---|---|---|
| 15 s vertical 4K at 30 fps | A CLI that takes width, height, fps and frame count. Output is 8-bit PNG | This rock shore scene. Video export (the README shows FFmpeg steps) |
| Realistic picture and Clay | Beauty and Clay from the same primary hits. A one-frame cut between them (timeline) | A gradual peel that follows the flow |
| Show meshes, particles, velocity | Particle simulation (`ParticleField`) | Render passes that show them |
| Waves and water flow | Analytic waves (`WaveField`), thin films running on surfaces (`Film`) | 3D fluid simulation, breaking waves |
| Bubble sizes and behavior | Foam intensity on waves (used for surface color and roughness) | Individual bubbles, merging, bursting, thin-film interference |
| Water absorption and refraction | An example that dims light from skin by liquid depth (`shower_film`) | Refraction. Water absorption in the built-in scenes |
| Rock detail and changing wetness | Procedural boulders (snowy shore scene), a wet sand material | Wet rock, drying or water running off over time |
| Water sound tied to the picture | Synthesized 48 kHz 24-bit stereo ambience (wind, surf). Strike sounds of the shishi-odoshi | Sound tied to a rock shore's motion, bubble sounds |
| Approximate but keep cause and effect | Volume conservation in the film. Approximations described in module docs | Anything that guarantees this for the whole request |
| Deterministic randomness | Hash-based randomness. Tests that results match across thread counts | — |
| Open the images and fix them | A diagnostic script (`scripts/qa_diagnostics.py`), QA JSON, review steps in the README | Automatic finding and fixing of faults |
