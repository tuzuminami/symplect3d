Write `scene.py`, a script for Blender {version} that uses its Python API. It runs headless
in an empty scene, without the default cube, light and camera. Any modelling method of
Blender is allowed: primitives, mesh data, modifiers, curves, booleans, geometry nodes and
shader nodes. Modifiers and instances are evaluated. Files, other programs and the network
are not available to the script, and it must not need add-ons or external assets.

Add your own lights, world and materials. The harness adds the fixed cameras, chooses the
render engine, image size and samples, and renders. Previews use EEVEE and final pictures
use Cycles with denoising, so materials should work in both. What the script prints is
returned to you. Blender's `name.001` is read as `name_001`.
