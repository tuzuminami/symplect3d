Write `scene.py`, a script for Blender {version} that uses its Python API. It runs headless
in an empty scene, without the default cube, light and camera. Any modelling method of
Blender is allowed: primitives, mesh data, modifiers, curves, booleans, geometry nodes and
shader nodes. Modifiers and instances are evaluated. Files, other programs and the network
are not available to the script, and it must not need add-ons or external assets.

Add your own lights, world and materials. The harness adds the fixed cameras, chooses the
render engine, image size and samples, and renders. Previews use EEVEE and final pictures
use Cycles with denoising, so materials should work in both. What the script prints is
returned to you. Blender's `name.001` is read as `name_001`.

Meshes are taken with the render settings of the modifiers, not with those of the viewport.
Objects that are hidden from the camera are refused, and so is everything that is drawn without
being a surface: hair, point clouds, volume objects and grease pencil. Convert such things to
meshes. Handlers, motion blur and Freestyle are off during a render.
Displacement in a material is drawn as bump, so put real relief into the mesh.
