"""Evidence adapter of the baseline arm. See docs/modeling-benchmark.md.

Runs inside an installed Blender that the harness starts as an external process. It runs
the scene script of the agent in an empty scene and writes the evidence that the contract
asks of both arms: one mesh per object and images of fixed cameras. It uses only the
public Python API and holds no code of Blender.

    Blender --background ... --python blender_evidence.py -- evidence SCENE --request FILE --out DIR
    Blender --background ... --python blender_evidence.py -- serve
"""

import contextlib
import io
import json
import math
import os
from pathlib import Path
import sys
import traceback

import bpy
from mathutils import Matrix, Vector
import numpy as np

GEOMETRY = {"MESH", "CURVE", "SURFACE", "META", "FONT"}
NOT_DRAWN = {"EMPTY", "CAMERA", "LIGHT", "LIGHT_PROBE", "ARMATURE", "LATTICE", "SPEAKER"}


def object_name(name):
    return name.replace(".", "_").lower()


def is_ground(name):
    return name == "ground" or name.startswith("ground_")


def run_scene(path):
    """Run the script in an empty scene. Returns what it printed, and whether it finished."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    log = io.StringIO()
    source = Path(path).read_text(encoding="utf-8")
    with contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
        try:
            exec(compile(source, "scene.py", "exec"), {"__name__": "__main__", "__file__": "scene.py"})
            return log.getvalue(), True
        except (Exception, SystemExit) as error:
            frames = [f for f in traceback.extract_tb(error.__traceback__) if f.filename == "scene.py"]
            for frame in frames:
                print(f"scene.py line {frame.lineno}, in {frame.name}")
            if isinstance(error, SyntaxError):
                print(f"scene.py line {error.lineno}")
            print(f"{type(error).__name__}: {error}")
            return log.getvalue(), False


def clear_handlers():
    """Drop functions that would run during a render, so that no picture gets other objects."""
    for name in dir(bpy.app.handlers):
        if name.startswith(("render_", "frame_change_", "depsgraph_update_")):
            getattr(bpy.app.handlers, name).clear()


def same_in_every_picture():
    """Refuse or switch off what only some of the pictures would show."""
    def walk(layer):
        yield layer
        for child in layer.children:
            yield from walk(child)
    for layer in walk(bpy.context.view_layer.layer_collection):
        if not layer.exclude and (layer.holdout or layer.indirect_only):
            raise ValueError(f"collection {layer.name!r} is a holdout or indirect only, so pictures lack it")
    render = bpy.context.scene.render
    render.use_freestyle = render.use_motion_blur = False
    for material in bpy.data.materials:
        if material.displacement_method != "BUMP":
            material.displacement_method = "BUMP"  # Only Cycles would move the surface.
            print(f"material {material.name!r}: displacement is drawn as bump")


def require_surface(item):
    """What a picture shows must be handed over as a mesh, and the other way round."""
    obj = item.object
    if obj.type not in GEOMETRY:
        raise ValueError(f"object {obj.name!r} is drawn as {obj.type}, which is no closed surface. "
                         "Convert it to a mesh")
    if any(p.settings.type == "HAIR" and p.settings.render_type == "PATH" for p in obj.original.particle_systems):
        raise ValueError(f"object {obj.name!r} draws hair, which is no closed surface. Convert it to a mesh")
    for source in (obj.original, item.parent.original if item.parent else obj.original):
        if not source.visible_camera or source.is_holdout or source.is_shadow_catcher:
            raise ValueError(f"object {source.name!r} is hidden from the camera. Delete it or set hide_render")


def corner_mesh(obj, matrix):
    """World positions and normals of every triangle corner, or None without faces."""
    try:
        mesh = obj.to_mesh()
    except RuntimeError:
        return None
    try:
        if mesh is None or not mesh.polygons:
            return None
        mesh.calc_loop_triangles()
        count = len(mesh.loop_triangles)
        corners = np.empty(count * 3, np.int32)
        mesh.loop_triangles.foreach_get("vertices", corners)
        loops = np.empty(count * 3, np.int32)
        mesh.loop_triangles.foreach_get("loops", loops)
        points = np.empty(len(mesh.vertices) * 3, np.float32)
        mesh.vertices.foreach_get("co", points)
        normals = np.empty(len(mesh.loops) * 3, np.float32)
        mesh.corner_normals.foreach_get("vector", normals)
    finally:
        obj.to_mesh_clear()
    world = np.array(matrix, float)
    # Move each vertex once. Its copies in the corners then stay equal, and the mesh closed.
    p = (points.reshape(-1, 3) @ world[:3, :3].T + world[:3, 3]).astype("<f4")[corners]
    n = normals.reshape(-1, 3)[loops] @ np.linalg.pinv(world[:3, :3])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-20)
    if np.linalg.det(world[:3, :3]) < 0:  # A mirrored object would turn inside out.
        p, n = (v.reshape(-1, 3, 3)[:, ::-1].reshape(-1, 3) for v in (p, n))
    return np.hstack([p, n]).astype("<f4")


def write_ply(path, data):
    faces = np.zeros(len(data) // 3, dtype=[("n", "u1"), ("v", "<u4", 3)])
    faces["n"], faces["v"] = 3, np.arange(len(data)).reshape(-1, 3)
    fields = "".join(f"property float {name}\n" for name in ("x", "y", "z", "nx", "ny", "nz"))
    header = (f"ply\nformat binary_little_endian 1.0\nelement vertex {len(data)}\n{fields}"
              f"element face {len(faces)}\nproperty list uchar uint vertex_indices\nend_header\n")
    path.write_bytes(header.encode() + data.tobytes() + faces.tobytes())


class Handover(bpy.types.RenderEngine):
    """Writes the meshes as a render sees them. Modifiers, for example a subdivision, have
    other settings for the viewport, which is what a script gets outside a render."""
    bl_idname, bl_label = "BENCHMARK_HANDOVER", "Benchmark handover"
    out = found = error = None

    def render(self, depsgraph):
        try:
            Handover.found = write_objects(Handover.out, depsgraph)
        except Exception as error:  # Blender would only print it.
            Handover.error = error


bpy.utils.register_class(Handover)


def write_meshes(request, out):
    (out / "meshes").mkdir()
    Handover.out, Handover.found, Handover.error = out, None, None
    scene = bpy.context.scene
    engine = scene.render.engine
    scene.render.engine = Handover.bl_idname
    scene.render.use_compositing = scene.render.use_sequencer = False
    scene.camera = add_camera(next(iter(request["views"].values())))
    bpy.ops.render.render()
    scene.render.engine = engine
    if Handover.error or Handover.found is None:
        raise ValueError(str(Handover.error or "the scene could not be rendered"))
    return Handover.found


def write_objects(out, depsgraph):
    found, names, shapes = [], set(), {}
    for item in depsgraph.object_instances:
        obj = item.object
        source = obj.original
        if obj.type in NOT_DRAWN or source.hide_render or not item.show_self:
            continue
        require_surface(item)
        name = object_name(obj.name)
        if item.is_instance:
            name += "_" + "_".join(str(i) for i in item.persistent_id if i != 0x7fffffff)
        data = corner_mesh(obj, item.matrix_world)
        if data is None:
            continue
        # A render lists curves, text and the like a second time, as the mesh made from them.
        if source.type != "MESH":
            same = shapes.setdefault(source.name, [])
            if obj.type == "MESH" and any(len(s) == len(data) and np.allclose(s, data, atol=1e-5) for s in same):
                continue
            same.append(data)
        if name in names:
            raise ValueError(f"two objects are called {name}")
        names.add(name)
        file = f"meshes/{len(found):04d}.ply"
        write_ply(out / file, data)
        found.append({"name": name, "mesh": file})
    return found


def add_camera(view):
    data = bpy.data.cameras.new("benchmark camera")
    data.sensor_fit = "VERTICAL"
    data.clip_start, data.clip_end = 0.01, 1000
    if view["projection"] == "orthographic":
        data.type, data.ortho_scale = "ORTHO", view["height_m"]
    else:
        data.angle = math.radians(view["fov_y_deg"])
    forward = (Vector(view["target"]) - Vector(view["position"])).normalized()
    right = forward.cross(Vector(view["up"])).normalized()
    axes = Matrix([right, right.cross(forward), -forward]).transposed()
    camera = bpy.data.objects.new("benchmark camera", data)
    camera.matrix_world = Matrix.Translation(view["position"]) @ axes.to_4x4()
    bpy.context.scene.collection.objects.link(camera)
    return camera


def add_ground():
    mesh = bpy.data.meshes.new("ground")
    mesh.from_pydata([(-50, -50, 0), (50, -50, 0), (50, 50, 0), (-50, 50, 0)], [], [(0, 1, 2, 3)])
    ground = bpy.data.objects.new("ground", mesh)
    bpy.context.scene.collection.objects.link(ground)


def grey_material():
    material = bpy.data.materials.new("benchmark grey")
    material.use_nodes = True
    shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (0.5, 0.5, 0.5, 1)
    shader.inputs["Roughness"].default_value = 0.8
    return material


def choose_engine(scene, stage, samples, quality):
    """Workbench for mask and draft. EEVEE for previews and Cycles on the CPU for finals."""
    if stage in ("mask", "draft"):
        scene.render.engine = "BLENDER_WORKBENCH"
        shading = scene.display.shading
        shading.color_type = "SINGLE"
        shading.show_object_outline = shading.show_specular_highlight = False
        shading.background_type = "VIEWPORT"
        flat = stage == "mask"
        shading.light = "FLAT" if flat else "STUDIO"
        shading.show_shadows = shading.show_cavity = not flat
        shading.single_color = (0, 0, 0) if flat else (0.6, 0.6, 0.6)
        shading.background_color = (1, 1, 1) if flat else (0.8, 0.8, 0.8)
        scene.display.render_aa = "OFF" if flat else "5"
        scene.view_settings.view_transform = "Standard"
        scene.view_settings.exposure, scene.view_settings.gamma = 0, 1
    elif quality == "preview":
        scene.render.engine = "BLENDER_EEVEE"
        scene.eevee.taa_render_samples = samples
    else:
        scene.render.engine = "CYCLES"
        scene.cycles.device = "CPU"
        scene.cycles.samples = samples
        scene.cycles.use_denoising = True
        scene.cycles.use_adaptive_sampling = False
        scene.cycles.seed = 0


def write_images(request, out):
    scene = bpy.context.scene
    (out / "images").mkdir()
    grounds = [o for o in scene.objects if is_ground(object_name(o.name))]
    if not grounds:
        add_ground()
        grounds = [scene.objects["ground"]]
    look = scene.view_settings
    kept = {name: getattr(look, name) for name in ("view_transform", "look", "exposure", "gamma")}
    layer = bpy.context.view_layer
    override = layer.material_override
    grey = grey_material()
    render = scene.render
    render.resolution_x, render.resolution_y = request["size"]
    render.resolution_percentage = 100
    render.use_border = render.film_transparent = False
    render.use_compositing = render.use_sequencer = False
    render.image_settings.file_format = "PNG"
    render.image_settings.color_mode, render.image_settings.color_depth = "RGB", "8"
    found = []
    for item in request["images"]:
        view, stage = request["views"][item["view"]], item["stage"]
        for name, value in kept.items():
            setattr(look, name, value)
        for ground in grounds:
            ground.hide_render = stage == "mask"
        layer.material_override = grey if stage == "lighting" else override
        choose_engine(scene, stage, request["samples"], request["quality"])
        scene.camera = add_camera(view)
        file = f"images/{item['view']}_{stage}.png"
        render.filepath = str(out / file)
        bpy.ops.render.render(write_still=True)
        found.append({"view": item["view"], "stage": stage, "path": file})
    return found


def evidence(scene, request_path, out):
    """Exit status as in the contract: 0 written, 1 the scene fails, 2 invalid request."""
    out = Path(out)
    try:
        request = json.loads(Path(request_path).read_text(encoding="utf-8"))
        if request["schema_version"] != 1:
            raise ValueError("unknown schema_version")
        out.mkdir(parents=True)
    except (OSError, KeyError, ValueError) as error:
        print(f"invalid request: {error}", file=sys.stderr)
        return 2
    log, ok = run_scene(scene)
    try:
        if ok:
            clear_handlers()
            bpy.context.view_layer.update()
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                same_in_every_picture()
            log += printed.getvalue()
            manifest = {"schema_version": 1, "units": "m", "up": "z",
                        "engine": {"name": "blender", "version": bpy.app.version_string},
                        "objects": write_meshes(request, out) if request["meshes"] else [],
                        "images": write_images(request, out)}
            (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n")
    except (RuntimeError, ValueError, AttributeError) as error:
        log, ok = f"{log}\n{type(error).__name__}: {error}", False
    (out / "log.txt").write_text(log, encoding="utf-8")
    return 0 if ok else 1


def main(arguments):
    if arguments == ["serve"]:
        for line in sys.stdin:
            job = json.loads(line)
            status = evidence(job["scene"], job["request"], job["out"])
            print("\n" + json.dumps({"evidence": job["out"], "exit": status}), flush=True)
        return 0
    if len(arguments) != 6 or arguments[0] != "evidence" or arguments[2::2] != ["--request", "--out"]:
        print("expected: evidence SCENE --request FILE --out DIR, or serve", file=sys.stderr)
        return 2
    return evidence(arguments[1], arguments[3], arguments[5])


status = main(sys.argv[sys.argv.index("--") + 1:])
sys.stdout.flush()
os._exit(status)
