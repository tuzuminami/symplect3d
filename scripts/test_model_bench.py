"""Check the modeling benchmark with a fake engine and a fake agent. Needs no Blender and no model."""
import concurrent.futures
import copy
import functools
import getpass
import io
import json
import math
import os
from pathlib import Path
import shutil
import stat
import sys
import tempfile
import threading
import time
import unittest
from contextlib import nullcontext, redirect_stderr, redirect_stdout
from types import SimpleNamespace
from unittest import mock

# Running this file by path puts the repository root on sys.path, not this directory.
SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))
import numpy as np  # noqa: E402

import model_bench as bench  # noqa: E402
import model_engine as engines  # noqa: E402
import model_geometry as geometry  # noqa: E402
import model_judge as judge  # noqa: E402

TASKS = bench.DATA / "tasks"
PRACTICE = TASKS / "practice_step_block.json"

# Answers the contract of docs/modeling-benchmark.md for both arms. Its scene is a JSON list of
# boxes: name, lower and upper corner.
ENGINE = """#!{python}
import json, os, sys, time
sys.path.insert(0, {scripts!r})
from pathlib import Path
import numpy as np
args = sys.argv[1:]
if args == ["--version"]: print("Blender 0.0 fake"); sys.exit()
args = args[args.index("--") + 1:] if "--" in args else args[1:]
if args == ["contract"]: print(json.dumps({{"evidence_contract": {contract}}})); sys.exit()
import model_geometry as g
sys.path.insert(0, str(Path({scripts!r})))

def box(low, high):
    p = np.array([[x, y, z] for x in (low[0], high[0]) for y in (low[1], high[1]) for z in (low[2], high[2])], float)
    f = [(0,1,3),(0,3,2),(4,6,7),(4,7,5),(0,4,5),(0,5,1),(2,3,7),(2,7,6),(0,2,6),(0,6,4),(1,5,7),(1,7,3)]
    return g.Mesh(p, np.array(f))

def evidence(scene, request, out):
    out = Path(out); (out / "meshes").mkdir(parents=True); (out / "images").mkdir()
    text, asked = Path(scene).read_text(), json.loads(Path(request).read_text())
    if "CRASH" in text: os._exit(7)
    if "SLEEP" in text: time.sleep(60)
    if "BLANK" in text: return 0
    try: boxes = json.loads(text)
    except ValueError as error:
        (out / "log.txt").write_text(f"scene line 1: {{error}}"); return 1
    (out / "log.txt").write_text("built")
    meshes = {{name: box(low, high) for name, low, high in boxes}}
    objects, images = [], []
    for name, mesh in meshes.items():
        g.write_ply(out / f"meshes/{{name}}.ply", mesh)
        objects.append({{"name": name, "mesh": f"meshes/{{name}}.ply"}})
    for item in asked["images"]:
        view = {{"name": item["view"], **asked["views"][item["view"]]}}
        dark = g.silhouette(g.merge(meshes.values()), view, asked["size"])
        path = f"images/{{item['view']}}_{{item['stage']}}.png"
        (out / path).write_bytes(g.png_bytes(np.where(dark[..., None], 0, 255).repeat(3, 2).astype(np.uint8)))
        images.append({{**item, "path": path}})
    (out / "manifest.json").write_text(json.dumps({{"schema_version": 1, "units": "m", "up": "z",
        "engine": {{"name": "fake", "version": "0"}}, "objects": objects, "images": images}}))
    return 0

if args[0] == "evidence": sys.exit(evidence(args[1], args[3], args[5]))
for line in sys.stdin:
    job = json.loads(line)
    print(json.dumps({{"evidence": job["out"], "exit": evidence(**job)}}), flush=True)
"""

# Speaks like the agent program: starts the tool server of its command line and uses it.
AGENT = """#!{python}
import json, os, subprocess, sys, time
if sys.argv[1:] == ["--version"]: print("0.0 fake agent"); sys.exit()
if sys.argv[1:] == ["auth", "status"]: print(json.dumps({{"loggedIn": {signed_in!r}}})); sys.exit()
option = lambda name: sys.argv[sys.argv.index(name) + 1]
prompt = json.loads(sys.stdin.readline())
server = json.loads(option("--mcp-config"))["mcpServers"]["bench"]
tools = subprocess.Popen([server["command"], *server["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
number = 0
def ask(method, **params):
    global number
    number += 1
    tools.stdin.write(json.dumps({{"jsonrpc": "2.0", "id": number, "method": method, "params": params}}) + "\\n")
    tools.stdin.flush()
    return json.loads(tools.stdout.readline())["result"]
def say(**event): print(json.dumps(event), flush=True)
print("cannot open", os.path.expanduser("~/settings"), file=sys.stderr)
say(type="system", subtype="init", model={model!r}, cwd=os.getcwd(), note="/Users" + "/somebody someone@example.org")
ask("initialize"); ask("tools/list")
for scene, tool in {steps!r}:
    open("scene.py", "w").write(scene)
    answer = ask("tools/call", name=tool)["content"]
    say(type="user", message={{"content": [
        {{"type": "image", "source": {{"type": "base64", "data": part["data"]}}}} if part["type"] == "image" else part
        for part in answer]}})
if {fail!r} == "HANG": time.sleep(60)
if {fail!r}: say(type="result", subtype="error", is_error=True, result={fail!r}); sys.exit(1)
say(type="result", subtype="success", is_error=False, duration_api_ms=1500, modelUsage={{{model!r}: {{
    "inputTokens": 10, "cacheCreationInputTokens": 200, "cacheReadInputTokens": 3000, "outputTokens": 40}},
    **{{name: dict.fromkeys(("inputTokens", "cacheCreationInputTokens", "cacheReadInputTokens", "outputTokens"), 1)
       for name in {more!r}}}}})
"""


def box(low, high):
    points = np.array([[x, y, z] for x in (low[0], high[0]) for y in (low[1], high[1])
                       for z in (low[2], high[2])], float)
    faces = [(0, 1, 3), (0, 3, 2), (4, 6, 7), (4, 7, 5), (0, 4, 5), (0, 5, 1), (2, 3, 7), (2, 7, 6),
             (0, 2, 6), (0, 6, 4), (1, 5, 7), (1, 7, 3)]
    return geometry.Mesh(points, np.array(faces))


def program(path, text, **values):
    path.write_text(text.format(python=sys.executable, scripts=str(SCRIPTS), **values))
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


class Folder(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        self.fake = program(self.root / "engine", ENGINE, contract=1)


# A block that three boxes can build, so that the fake engine can reach the target.
GOOD = [["base", [-0.2, -0.15, 0], [0.2, 0.15, 0.1]], ["post", [0.05, -0.05, 0.1], [0.15, 0.05, 0.3]]]
WIDE = [["base", [-0.25, -0.15, 0], [0.2, 0.15, 0.1]], GOOD[1]]


def block_task():
    task = json.loads(PRACTICE.read_text())
    task["id"] = "block"
    for part in task["reference"]["parts"]:
        part["cell_m"] = 0.01
        if part["part"] == "post":
            part["ops"] = [{"op": "add", "shape": "box", "min": GOOD[1][1], "max": GOOD[1][2]}]
    task["size"] = {"final": [120, 90], "preview": [120, 90]}
    return task


class CheckTest(unittest.TestCase):
    """Every check accepts a right shape and refuses a wrong one."""

    def check(self, spec, objects, parts=("a", "b"), targets=None):
        task = {"parts": [{"part": p, "count": [0, 9]} for p in parts], "checks": [{"id": "it", **spec}],
                "views": [VIEW]}
        found = geometry.check_geometry(task, objects, targets or {})
        return next(r for r in found if r["check"] == "it")["status"] == "pass"

    def both(self, spec, good, bad, **more):
        self.assertTrue(self.check(spec, good, **more))
        self.assertFalse(self.check(spec, bad, **more))

    def test_dimension(self):
        spec = {"type": "extent", "part": "a", "axis": "x", "measure": "size", "value": 1, "tol": 0.01}
        self.both(spec, {"a": box([0, 0, 0], [1.009, 1, 1])}, {"a": box([0, 0, 0], [1.011, 1, 1])})
        each = {**spec, "each": True}
        pair = {"a_1": box([0, 0, 0], [1, 1, 1]), "a_2": box([2, 0, 0], [3, 1, 1])}
        self.both(each, pair, {**pair, "a_2": box([2, 0, 0], [3.1, 1, 1])})
        self.assertFalse(self.check(spec, pair), "without `each` the part is measured as a whole")

    def test_grounding_and_contact(self):
        spec = {"type": "extent", "part": "a", "axis": "z", "measure": "min", "value": 0, "tol": 0.001}
        self.both(spec, {"a": box([0, 0, 0], [1, 1, 1])}, {"a": box([0, 0, 0.01], [1, 1, 1])})
        on = {**spec, "relative_to": {"part": "b", "measure": "max"}}
        base = {"b": box([0, 0, 0], [1, 1, 0.5])}
        self.both(on, {**base, "a": box([0, 0, 0.5], [1, 1, 1])}, {**base, "a": box([0, 0, 0.6], [1, 1, 1])})
        self.assertFalse(self.check(on, {"a": box([0, 0, 0.5], [1, 1, 1])}), "the other part is missing")

    def test_gap(self):
        spec = {"type": "gap", "part": "a", "axis": "x", "value": 0.1, "tol": 0.01}
        first = {"a_1": box([0, 0, 0], [1, 1, 1])}
        self.both(spec, {**first, "a_2": box([1.1, 0, 0], [2, 1, 1])}, {**first, "a_2": box([1.2, 0, 0], [2, 1, 1])})
        self.assertFalse(self.check(spec, first), "one object has no gap")

    def test_positions_need_one_object_each(self):
        spec = {"type": "positions", "part": "a", "axes": ["x", "y"], "at": [[0, 0], [2, 0]], "tol": 0.05}
        one, two = box([-0.5, -0.5, 0], [0.5, 0.5, 1]), box([1.5, -0.5, 0], [2.5, 0.5, 1])
        self.both(spec, {"a_1": two, "a_2": one}, {"a_1": one, "a_2": one})
        self.assertFalse(self.check(spec, {"a_1": one}))
        self.assertFalse(self.check({**spec, "at": [[0, 0], [0, 0]]}, {"a_1": one}), "counted twice")

    def test_arc(self):
        def ring(step, radius=1):
            at = [(radius * math.cos(math.radians(a)), radius * math.sin(math.radians(a)))
                  for a in (30, 30 + step, 30 + 2 * step)]
            return {f"a_{n}": box([x - .1, 0, z - .1], [x + .1, 1, z + .1]) for n, (x, z) in enumerate(at)}
        spec = {"type": "arc", "part": "a", "center_xz": [0, 0], "radius": 1, "tol": 0.01, "step_deg": 30,
                "step_tol_deg": 1}
        self.both(spec, ring(30), ring(33))
        self.assertFalse(self.check(spec, ring(30, 1.05)))

    def test_intersection(self):
        spec = {"type": "no_intersection", "tol": 0.002}
        a = box([0, 0, 0], [1, 1, 1])
        self.both(spec, {"a": a, "b": box([1, 0, 0], [2, 1, 1])}, {"a": a, "b": box([0.9, 0, 0], [2, 1, 1])})
        opened = geometry.Mesh(a.vertices, a.faces[2:])
        self.assertFalse(self.check(spec, {"a": opened, "b": box([0.5, 0, 0], [2, 1, 1])}), "not a solid")

    def test_rounded_seams_are_closed(self):
        cube = box([0, 0, 0], [1, 1, 1])
        corners = cube.vertices[cube.faces].reshape(-1, 3)
        faces = np.arange(len(corners)).reshape(-1, 3)
        noise = np.random.default_rng(1).uniform(-1, 1, corners.shape)
        self.assertEqual(geometry.Mesh(corners + 2.5e-7 * noise, faces).open_edges(), 0)
        self.assertGreater(geometry.Mesh(corners + 2e-5 * noise, faces).open_edges(), 0)
        self.assertGreater(geometry.Mesh(corners + 2.5e-7 * noise, faces[1:]).open_edges(), 0)

    def test_points_apart_are_not_one_point(self):
        """Two corners in one cell of a 4 µm grid can be 3 µm apart."""
        cube = box([0, 0, 0], [1, 1, 1])
        for gap, closed in ((0.9e-6, True), (2.94e-6, False)):
            corners = cube.vertices[cube.faces].reshape(-1, 3)
            corners[:3] += gap / math.sqrt(3)
            mesh = geometry.Mesh(corners, np.arange(len(corners)).reshape(-1, 3))
            self.assertEqual(self.failed_closed({"a": mesh}), not closed, gap)

    def failed_closed(self, objects):
        task = {"parts": [{"part": "a", "count": [0, 9]}], "checks": [], "views": [VIEW]}
        return [r["check"] for r in geometry.check_geometry(task, objects, {}) if r["status"] != "pass"] == ["closed objects"]

    def test_a_sheet_is_no_solid(self):
        cube, points = box([0, 0, 0], [1, 1, 1]), np.array([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]], float)
        turned = geometry.Mesh(cube.vertices, cube.faces[:, ::-1])
        sheets = {"two triangles": geometry.Mesh(points[:3], np.array([[0, 1, 2], [0, 2, 1]])),
                  "other diagonal": geometry.Mesh(points, np.array([[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]])),
                  "a wall twice": geometry.Mesh(cube.vertices, np.vstack([cube.faces, cube.faces[:1], cube.faces[:1, ::-1]]))}
        for name, mesh in sheets.items():
            self.assertTrue(self.failed_closed({"a": mesh}), name)
            self.assertTrue(self.failed_closed({"a": geometry.merge([cube, geometry.Mesh(mesh.vertices + 3, mesh.faces)])}), name)
        solids = {"inside out": turned, "two that share an edge": geometry.merge([cube, box([1, 1, 0], [2, 2, 1])]),
                  "a thin label": box([0, 0, 0], [1, 1, 1e-4]),
                  "hollow": geometry.merge([cube, geometry.Mesh(0.2 + 0.6 * turned.vertices, turned.faces)])}
        for name, mesh in solids.items():
            self.assertFalse(self.failed_closed({"a": mesh}), name)

    def test_a_small_solid_is_a_solid(self):
        """The contract names no least thickness. Only the rounding of a coordinate hides a volume."""
        small = box([0, 0, 0], [2e-6] * 3)
        for name, mesh in {"alone": small, "one metre away": geometry.Mesh(small.vertices + 1, small.faces),
                           "beside a large one": geometry.merge([box([1, 1, 0], [2, 2, 1]), small])}.items():
            self.assertFalse(self.failed_closed({"a": mesh}), name)
        corners, faces = np.array([[0, 0], [1, 0], [1, 1], [0, 1]], float), [[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]]
        for seed in range(50):  # A sheet in any direction, as a file with 32 bit numbers holds it.
            made = np.random.default_rng(seed)
            axes = np.linalg.qr(made.normal(size=(3, 3)))[0][:2]
            points = (corners * made.uniform(0.01, 1) @ axes + made.uniform(-2, 2, 3)).astype(np.float32)
            self.assertTrue(self.failed_closed({"a": geometry.Mesh(points.astype(float), np.array(faces))}), seed)

    def test_cutout(self):
        spec = {"type": "solid", "parts": ["a"], "min": [0.4, 0, 0], "max": [0.6, 1, 1], "fill": [0, 0.05]}
        halves = {"a_1": box([0, 0, 0], [0.4, 1, 1]), "a_2": box([0.6, 0, 0], [1, 1, 1])}
        self.both(spec, halves, {"a": box([0, 0, 0], [1, 1, 1])})

    def test_level_and_relief(self):
        # A plate whose narrow groove is 0.1 deep.
        groove = {"a_1": box([0, 0, 0], [0.45, 1, 1]), "a_2": box([0.45, 0, 0], [0.55, 1, 0.9]),
                  "a_3": box([0.55, 0, 0], [1, 1, 1])}
        flat = {"a": box([0, 0, 0], [1, 1, 1])}
        window = {"parts": ["a"], "side": "+z", "window": [[0.05, 0.05], [0.95, 0.95]], "step_m": 0.02}
        level = {"type": "level", "value": 1, "tol": 0.01, "min_share": 0.95, **window}
        self.both(level, flat, groove)
        relief = {"type": "relief", "square_m": 0.3, "depth_m": 0.05, "share": [0.05, 0.3], **window}
        self.both(relief, groove, flat)
        # A window at each of two places. The groove is at only one of them.
        places = {**level, "window": [[-0.02, -0.02], [0.02, 0.02]], "step_m": 0.01}
        self.both({**places, "at": [[0.2, 0.5], [0.5, 0.5]]}, flat, groove)
        self.assertTrue(self.check({**places, "at": [[0.2, 0.5], [0.8, 0.5]]}, groove))

    def test_separate_dents(self):
        def pits(*centres):
            # Blocks side by side, lower where a pit is.
            edges = sorted({0, 1, *(e for c in centres for e in (c - 0.05, c + 0.05))})
            return {f"a_{n}": box([low, 0, 0], [high, 1, 0.9 if any(abs((low + high) / 2 - c) < 0.05
                                                                    for c in centres) else 1])
                    for n, (low, high) in enumerate(zip(edges, edges[1:]))}
        task = {"parts": [{"part": "a", "count": [0, 9]}], "views": [VIEW], "checks": [
            {"id": "dents", "type": "relief", "parts": ["a"], "side": "+z", "step_m": 0.02, "square_m": 0.3,
             "window": [[0, 0], [1, 1]], "depth_m": 0.05, "share": [0.01, 0.5], "spots": 2, "spot_m": 0.06}]}

        def failed(objects):
            return [r["check"] for r in geometry.check_geometry(task, objects, {}) if r["status"] != "pass"]
        self.assertEqual(failed(pits(0.3, 0.7)), [])
        self.assertEqual(failed(pits(0.3)), ["dents, separate"])
        task["checks"][0]["spot_m"] = 0.5
        self.assertEqual(failed(pits(0.3, 0.7)), ["dents, separate"], "specks do not count")

    def test_silhouette(self):
        cube = {"a": box([-.5, -.5, 0], [.5, .5, 1])}
        target = {"front": geometry.silhouette(cube["a"], VIEW, (80, 60))}
        self.both({"type": "silhouette", "view": "front", "min_iou": 0.97}, cube,
                  {"a": box([-.5, -.5, 0], [.6, .5, 1])}, targets=target)

    def test_count_and_unknown_names(self):
        task = {"parts": [{"part": "a", "count": [1, 1]}], "checks": [], "views": [VIEW]}
        cube = box([0, 0, 0], [1, 1, 1])

        def failed(objects):
            return [r["check"] for r in geometry.check_geometry(task, objects, {}) if r["status"] != "pass"]
        self.assertEqual(failed({"a": cube, "detail_x": cube}), [])
        self.assertEqual(failed({"a_1": cube, "a_2": cube}), ["count a"])
        self.assertEqual(failed({"a": cube, "extra": cube}), ["known names"])
        opened = geometry.Mesh(cube.vertices, cube.faces[1:])
        self.assertEqual(failed({"a": opened}), ["closed objects"])
        self.assertEqual(failed({"a": cube, "detail_x": opened}), ["closed objects"])


VIEW = {"name": "front", "projection": "orthographic", "position": [0, -5, .5], "target": [0, 0, .5],
        "up": [0, 0, 1], "height_m": 2, "render": True}


def own_checks(path):
    task = geometry.load_task(path)
    objects = geometry.reference(task)
    results = geometry.check_geometry(task, objects, geometry.silhouettes(task, objects))
    return path.name, [r for r in results if r["status"] != "pass"]


class TaskTest(unittest.TestCase):
    def test_every_rivet_and_recess_is_checked(self):
        """Faults at places that a look at the first rivet or recess would miss."""
        def parts(name, part):
            task = geometry.load_task(TASKS / f"{name}.json")
            task["reference"]["parts"] = [p for p in task["reference"]["parts"] if p["part"] == part]
            task["checks"] = [c for c in task["checks"] if c["type"] == "level" and "at" in c]

            def failed(objects):
                return [r["check"] for r in geometry.check_geometry(task, objects, {})
                        if r["check"] in {c["id"] for c in task["checks"]} and r["status"] != "pass"]
            return geometry.reference(task), failed
        rivets, failed = parts("riveted_plate", "rivet")
        self.assertEqual(failed(rivets), [])

        def without(x, z):
            def there(mesh):
                low, high = mesh.bounds()
                return low[0] < x < high[0] and low[2] < z < high[2]
            left = {name: mesh for name, mesh in rivets.items() if not there(mesh)}
            self.assertEqual(len(left), len(rivets) - 1)
            return left
        self.assertEqual(failed(without(0.03, 0.79)), ["rivet heads on the strap"])
        self.assertEqual(failed(without(0.57, 0.79)), ["rivet heads on the plates"])
        body, failed = parts("sf_housing", "body")
        self.assertEqual(failed(body), [])
        plug = box([0.145, -0.15, 0.185], [0.175, -0.12, 0.215])
        self.assertEqual(failed({**body, "body_plug": plug}), ["bolt recesses"])

    def test_every_reference_meets_its_own_conditions(self):
        paths = [*TASKS.glob("*.json"), bench.DATA / "speed/speed_blocks.json"]
        self.assertEqual(len(paths), 6)
        with concurrent.futures.ProcessPoolExecutor(min(4, os.cpu_count())) as pool:
            for name, failed in pool.map(own_checks, paths):
                with self.subTest(name):
                    self.assertEqual(failed, [])

    def test_four_public_tasks_with_equal_limits(self):
        tasks = [geometry.load_task(p) for p in TASKS.glob("*.json")]
        public = [t for t in tasks if t["purpose"] == "benchmark"]
        self.assertEqual(len(public), 4)
        self.assertEqual(len({json.dumps(t["limits"]) for t in public}), 1)

    def test_refused_task_files(self):
        faults = {
            "limits": lambda t: t["limits"].pop("revisions"), "view": lambda t: t["checks"][-1].update(view="x"),
            "part": lambda t: t["checks"][0].update(part="x"), "type": lambda t: t["checks"][0].update(type="x"),
            "reference": lambda t: t["reference"]["parts"].pop(), "id": lambda t: t.update(id="../x")}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "task.json"
            for name, fault in faults.items():
                task = json.loads(PRACTICE.read_text())
                path.write_text(json.dumps(task))
                geometry.load_task(path)
                fault(task)
                path.write_text(json.dumps(task))
                with self.subTest(name), self.assertRaises(geometry.EvidenceError):
                    geometry.load_task(path)


class EvidenceTest(Folder):
    def evidence(self, change=None):
        task, size = block_task(), [120, 90]
        folder = tempfile.mkdtemp(dir=self.root)
        engine = engines.Engine("symplect3d", "process", Path(folder) / "own", self.fake, False)
        request = engines.request_for(task, geometry.wanted_images(task), "final", size, 1)
        out = engine.evidence(json.dumps(GOOD), request, 60).out
        if change:
            change(out)
        return task, geometry.load_evidence(out), size

    def ground(self, top):
        def change(out):
            geometry.write_ply(out / "meshes/ground.ply", box([-1, -1, -0.1], [1, 1, top]))
            data = json.loads((out / "manifest.json").read_text())
            data["objects"].append({"name": "ground", "mesh": "meshes/ground.ply"})
            (out / "manifest.json").write_text(json.dumps(data))
        return change

    def failed(self, change=None, size=None):
        task, evidence, asked = self.evidence(change)
        return [r["check"] for r in geometry.check_images(task, evidence, size or asked, 0.98) if r["status"] != "pass"]

    def test_pictures(self):
        def manifest(edit):
            def change(out):
                data = json.loads((out / "manifest.json").read_text())
                edit(data)
                (out / "manifest.json").write_text(json.dumps(data))
            return change

        def flat(out):
            (out / "images/hero_final.png").write_bytes(geometry.png_bytes(np.full((90, 120, 3), 90, np.uint8)))

        def red(out):
            (out / "images/hero_final.png").write_bytes(
                geometry.png_bytes(np.full((90, 120, 3), (255, 0, 0), np.uint8)))

        def other_mask(out):
            (out / "images/front_mask.png").write_bytes((out / "images/top_mask.png").read_bytes())
        self.assertEqual(self.failed(), [])
        self.assertEqual(self.failed(manifest(lambda d: d["images"].pop())), ["image hero final"])
        self.assertEqual(self.failed(flat), ["image hero final"])
        self.assertEqual(self.failed(red), ["image hero final"])
        self.assertEqual(self.failed(other_mask), ["image front mask"])
        self.assertEqual(len(self.failed(size=[64, 48])), 5)
        self.assertEqual(self.failed(self.ground(0.004)), [])
        with self.assertRaisesRegex(geometry.EvidenceError, "ground must stay below"):
            self.evidence(self.ground(0.3))
        for edit in (lambda d: d.update(units="cm"), lambda d: d["objects"][0].update(mesh="../x.ply"),
                     lambda d: d["objects"].append(d["objects"][0])):
            with self.assertRaises(geometry.EvidenceError):
                self.evidence(manifest(edit))


class EngineTest(Folder):
    def engine(self, mode, binary=None):
        made = engines.Engine("symplect3d", mode, self.root / f"own-{mode}", binary or self.fake, False)
        self.addCleanup(made.close)
        return made

    def test_failures_stay_in_their_request(self):
        request = engines.request_for(block_task(), [], "preview", [120, 90], 1)
        for mode in engines.MODES:
            with self.subTest(mode):
                engine = self.engine(mode)
                seen = [engine.evidence(scene, request, limit) for scene, limit in (
                    (json.dumps(GOOD), 60), ("nonsense", 60), ("CRASH", 60), (json.dumps(GOOD), 60),
                    ("SLEEP", 1.5), (json.dumps(GOOD), 60))]
                self.assertEqual([o.status for o in seen], ["ok", "scene_error", "crash", "ok", "timeout", "ok"])
                resident = [True, False, False, True, False, True]
                self.assertEqual([o.first for o in seen], resident if mode == "resident" else [True] * 6)
                self.assertIn("scene line 1", seen[1].log)
                engine.close()
                self.assertGreater(max(p for p in engine.peaks if p), 1_000_000)

    def test_nothing_outside_is_read(self):
        """An engine runs the script of an agent, which can replace its folder or its log."""
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "log.txt").write_text("SECRET")
        (outside / "manifest.json").write_text("{}")

        def folder(out):
            out.symlink_to(outside)

        def log(out):
            out.mkdir()
            (out / "log.txt").symlink_to(outside / "log.txt")

        def second_name(out):
            out.mkdir()
            os.link(outside / "log.txt", out / "log.txt")

        def pipe(out):
            out.mkdir()
            os.mkfifo(out / "log.txt")
        request = engines.request_for(block_task(), [], "preview", [120, 90], 1)
        for plant in (folder, log, second_name, pipe):
            with self.subTest(plant.__name__):
                engine = self.engine("process")
                engine._process = lambda scene, asked, out, timeout: (plant(out), "ok", 1, True, None, "printed")[1:]
                outcome = engine.evidence("x", request, 60)
                self.assertEqual(outcome.log, "printed")
                with self.assertRaises(geometry.EvidenceError):
                    geometry.load_evidence(outcome.out)
                with self.assertRaises(geometry.EvidenceError):
                    geometry.copy_evidence(outcome.out, self.root / f"copy-{plant.__name__}")
                engine.own.rename(self.root / f"done-{plant.__name__}")

    def test_the_sandbox_names_what_is_allowed(self):
        own = Path("/private/tmp/it")
        text = engines.sandbox_profile(own, own / "box", Path("/Applications/A.app/Contents/MacOS/A"), Path("/cache"))
        self.assertIn("(deny default)", text)
        self.assertNotIn("(allow default)", text)
        writes = [line for line in text.splitlines() if line.startswith("(allow") and "file-write*" in line]
        self.assertEqual(writes, ['(allow file-write* (subpath "/private/tmp/it/box") (literal "/dev/null") '
                                  '(literal "/dev/dtracehelper"))'])
        for line in text.splitlines():
            if line.startswith("(allow file-read*"):
                for shared in ("/private/var/folders", '"/private/tmp"', "/Users", "/cache", '"/Applications"'):
                    self.assertNotIn(shared, line)
        self.assertIn('file-write* (subpath "/cache")', engines.sandbox_profile(
            own, own / "box", Path("/bin/x"), Path("/cache"), share_cache=True))

    @unittest.skipUnless(sys.platform == "darwin", "needs the sandbox of macOS")
    def test_the_sandbox_confines_a_program(self):
        own, other = self.root / "own", self.root / "other"
        (own / "box").mkdir(parents=True), other.mkdir()
        (own / "request.json").write_text("asked"), (other / "secret").write_text("SECRET")
        (own / "profile.sb").write_text(engines.sandbox_profile(own, own / "box", Path("/bin/bash")))

        def tried(script):
            return engines.subprocess.run([str(engines.SANDBOX), "-f", str(own / "profile.sb"), "/bin/bash", "-c", script],
                                          cwd=own / "box", capture_output=True, text=True)
        self.assertEqual(tried(f"read -r x < {own}/request.json; echo $x > answer; read -r y < answer; echo $y").stdout, "asked\n")
        for script in (f"read -r x < {other}/secret && echo $x", f"echo x > {own}/request.json",
                       f"echo x > {other}/new", f"echo x > {own}/new", "echo x > /private/tmp/s3dbench-escape",
                       "exec /bin/ls /", "(echo x)", "exec 3<>/dev/tcp/127.0.0.1/9"):
            done = tried(script)
            self.assertNotEqual(done.returncode, 0, script)
            self.assertIn("not permitted", done.stderr, script)
            self.assertNotIn("SECRET", done.stdout)
        self.assertEqual((own / "request.json").read_text(), "asked")
        self.assertEqual([p.name for p in other.iterdir()], ["secret"])

    def test_one_changed_file_is_another_installation(self):
        bundle = self.root / "A.app"
        for name in ("Contents/MacOS/A", "Contents/lib/a.py", "Contents/lib/__pycache__/a.pyc"):
            (bundle / name).parent.mkdir(parents=True, exist_ok=True)
            (bundle / name).write_text(name)
        binary = bundle / "Contents/MacOS/A"
        first = engines.identity("blender", binary)
        (bundle / "Contents/lib/__pycache__/a.pyc").write_text("new")
        self.assertEqual(engines.identity("blender", binary), first)
        (bundle / "Contents/lib/a.py").write_text("new")
        self.assertNotEqual(engines.identity("blender", binary), first)

    def test_unavailable_is_not_a_failure(self):
        old = program(self.root / "old", "#!{python}\nimport sys\nsys.exit(2)\n")
        later = program(self.root / "later", ENGINE, contract=2)
        for binary, reason in ((self.root / "missing", "not installed"), (old, "no `scene evidence`"),
                               (later, "contract 2")):
            with self.subTest(binary.name), self.assertRaisesRegex(engines.Unavailable, reason):
                self.engine("process", binary)

    def test_median_and_p95(self):
        values = engines.spread([n / 1000 for n in range(1, 21)])
        self.assertEqual((values["median"]["value"], values["p95"]["value"]), (10.5, 19))
        few = engines.spread([0.001] * 19)
        self.assertEqual((few["median"]["value"], few["p95"]["status"]), (1, "not_measured"))
        self.assertEqual(engines.spread([])["median"]["status"], "not_measured")


class SessionTest(Folder):
    def session(self, **limits):
        task = block_task()
        task["limits"].update(limits)
        work, keep = self.root / "work", self.root / "keep"
        work.mkdir(), keep.mkdir()
        rules = geometry.load_json(bench.DATA / "rules.json")
        engine = engines.Engine("blender", "resident", self.root / "own", self.fake, False)
        self.addCleanup(engine.close)
        made = bench.Session(task, rules, engine, work, keep)
        made.begin()
        return made

    def use(self, session, scene, tool):
        session.scene.write_text(scene if isinstance(scene, str) else json.dumps(scene))
        return session.call(tool)

    def test_revisions(self):
        session = self.session(revisions=3)
        self.assertIn("no scene.py", session.call("check")[0])
        for scene, tool, count in ((WIDE, "check", 1), (WIDE, "preview", 1), ("nonsense", "check", 2), (GOOD, "check", 3)):
            self.use(session, scene, tool)
            self.assertEqual(session.revisions, count)
        self.use(session, WIDE, "check")
        self.assertEqual((session.ended_by.status, session.revisions), ("revision_limit", 3))

    def test_submit(self):
        session = self.session()
        self.assertIn("FAIL base width", self.use(session, WIDE, "submit")[0])
        self.assertIsNone(session.ended_by)
        text, picture = self.use(session, GOOD, "preview")
        self.assertIn("17 of 17 scripted conditions hold", text)
        self.assertEqual(picture[:4], b"\x89PNG")
        self.assertIn("Accepted", self.use(session, GOOD, "submit")[0])
        self.assertEqual(session.ended_by.status, "submitted")
        self.assertEqual(len(session.submission["images"]), 5)
        self.assertIn("has ended", session.call("check")[0])

    def test_a_submission_holds_no_linked_files(self):
        session = self.session()
        secret = self.root / "secret.txt"
        secret.write_text("not for the record")
        real = session.engine.evidence

        def planted(text, request, limit):
            outcome = real(text, request, limit)
            (outcome.out / "planted").symlink_to(secret)
            (outcome.out / "images/more.png").symlink_to(secret)
            return outcome
        session.engine.evidence = planted
        self.assertIn("Accepted", self.use(session, GOOD, "submit")[0])
        folder = session.keep / "submission"
        names = {str(path.relative_to(folder)) for path in folder.rglob("*") if path.is_file()}
        manifest = json.loads((folder / "manifest.json").read_text())
        self.assertEqual(names, {"manifest.json", "scene.py", *(o["mesh"] for o in manifest["objects"]),
                                 *(i["path"] for i in manifest["images"])})

    def test_clock_counts_agent_and_engine_only(self):
        now = [0.0]
        session = self.session()
        session.watch = bench.Stopwatch(lambda: now[0])
        session.begin()

        def spend(seconds, real):
            def slow(*args, **more):
                now[0] += seconds
                return real(*args, **more)
            return slow

        def evidence(text, request, limit, real=session.engine.evidence):
            outcome = real(text, request, limit)
            outcome.seconds = 1000 if request["quality"] == "final" else 10
            now[0] += outcome.seconds
            return outcome
        session.engine.evidence = evidence
        with mock.patch.object(geometry, "check_geometry", spend(100, geometry.check_geometry)), \
                mock.patch.object(engines, "request_for", spend(1000, engines.request_for)):
            now[0] += 1  # The agent writes.
            self.use(session, GOOD, "preview")
            now[0] += 2
            self.use(session, GOOD, "submit")
        now[0] += 5000
        self.assertEqual(session.active(), 1 + 10 + 2 + 10)
        self.assertEqual((session.harness(), session.final_render, session.engine_s), (3300, 1000, 20))

    def test_final_pictures_that_fail_are_not_accepted(self):
        session = self.session()
        real = session.engine.evidence

        def broken(text, request, limit):
            outcome = real(text, request, limit)
            if request["quality"] == "final":
                (outcome.out / "images/hero_final.png").write_bytes(
                    geometry.png_bytes(np.zeros((90, 120, 3), np.uint8)))
            return outcome
        session.engine.evidence = broken
        self.assertIn("Not accepted", self.use(session, GOOD, "submit")[0])
        self.assertIsNone(session.submission)

    def test_the_final_run_is_judged_again(self):
        """A scene can build another shape for the final render than for the check before."""
        opened = box(*GOOD[1][1:])
        opened = geometry.Mesh(opened.vertices, opened.faces[1:])

        def wide(out):
            geometry.write_ply(out / "meshes/base.ply", box(*WIDE[0][1:]))

        def hole(out):
            geometry.write_ply(out / "meshes/post.ply", opened)
        session = self.session()
        real = session.engine.evidence
        for change, fault in ((hole, "FAIL closed objects"), (wide, "FAIL base width")):
            def other(text, request, limit):
                outcome = real(text, request, limit)
                if request["quality"] == "final":
                    change(outcome.out)
                return outcome
            session.engine.evidence = other
            said = self.use(session, GOOD, "submit")[0]
            self.assertIn("Not accepted", said)
            self.assertIn(fault, said)
            self.assertIsNone(session.submission)
            self.assertFalse((session.keep / "submission").exists())
        session.engine.evidence = real
        self.assertIn("Accepted", self.use(session, GOOD, "submit")[0])

    def test_a_preview_without_its_picture_gives_no_time(self):
        session = self.session()
        real = session.engine.evidence

        def blank(text, request, limit):
            outcome = real(text, request, limit)
            (outcome.out / "images/hero_final.png").write_bytes(
                geometry.png_bytes(np.full((90, 120, 3), (255, 0, 0), np.uint8)))
            return outcome
        session.engine.evidence = blank
        text, picture = self.use(session, GOOD, "preview")
        self.assertIn("17 of 17 scripted conditions hold", text)
        self.assertIn("one flat colour", text)
        found = engines.summary(session.previews)
        self.assertEqual((found["failed"], found["first"]["runs"]), (1, 0))

    def test_a_warm_up_is_outside_the_clock(self):
        now = [0.0]
        session = self.session()
        session.watch = bench.Stopwatch(lambda: now[0])
        request = engines.request_for(block_task(), [("hero", "final")], "preview", [64, 48], 1)
        session.engine.warm_up = json.dumps(GOOD), request
        seen = []

        def evidence(text, request, limit, real=session.engine.evidence):
            outcome = real(text, request, limit)
            seen.append(outcome.first)
            now[0] += 10
            return outcome
        session.engine.evidence = evidence
        session.begin()
        for scene, active in ((GOOD, 10), ("CRASH", 20), (GOOD, 30)):  # A crash needs a new process.
            self.use(session, scene, "check")
            self.assertEqual(session.active(), active)
        self.assertEqual(seen, [True, False, False, True, False])
        self.assertEqual(session.harness(), 20)
        self.assertEqual([s["warm_up"] for s in session.engine.starts], ["ok", "ok"])
        session.engine.close()
        session.engine.warm_up = "BLANK", request
        with self.assertRaisesRegex(RuntimeError, "warm-up"):
            session.engine.warm(60)
        session.engine.close()
        session.engine.warm_up = None
        session.engine.evidence(json.dumps(GOOD), request, 60)
        self.assertEqual([s["warm_up"] == "ok" for s in session.engine.starts], [True, True, False, False])

    def test_a_fault_of_the_harness_ends_the_attempt(self):
        session = self.session()
        server = bench.ToolServer(session, self.root / "tools.sock")
        self.addCleanup(server.close)
        line = json.dumps({"id": 1, "method": "tools/call", "params": {"name": "check"}})
        with mock.patch.object(session, "call", side_effect=OSError(28, "No space left on device")):
            self.assertIsNone(server.contained(line))
        self.assertEqual(session.ended_by.status, "harness_error")
        self.assertIn("No space left", session.ended_by.detail)


class UsageTest(unittest.TestCase):
    def test_only_faults_from_outside_may_be_repeated(self):
        def status(**result):
            return bench.failure(result, 1)[0]
        retryable = geometry.load_json(bench.DATA / "rules.json")["retryable"]
        self.assertEqual(bench.failure(None, 139)[0], "api_error")
        for text in ("API Error: 529 Overloaded", "You've hit your session limit", "Connection error.",
                     "Request timed out", "Please run /login", "API Error: 500"):
            self.assertEqual(status(result=text), "api_error", text)
        self.assertEqual(status(result="?", api_error_status=503), "api_error")
        for more in ({"result": "Prompt is too long", "api_error_status": 400}, {"subtype": "error_during_execution"},
                     {"result": "response exceeded the 32000 output token maximum"}):
            self.assertEqual(status(**more), "agent_error", more)
        self.assertFalse({"agent_error", "overran"} & set(retryable))

    def test_every_model_must_be_the_one_of_the_rules(self):
        init = {"type": "system", "subtype": "init", "model": "m[1m]"}
        message = {"type": "assistant", "message": {"id": "1", "model": "m", "usage": {}}}
        own = {"type": "assistant", "message": {"id": "2", "model": "<synthetic>", "usage": {}}}
        result = {"type": "result", "modelUsage": {"m": {}}}
        session = SimpleNamespace(ended_by=bench.Stop("gave_up", ""), task=block_task())
        for events, status in (([init, message, own, result], "gave_up"),
                               ([init, message, {**result, "modelUsage": {"m": {}, "small": {}}}], "wrong_model"),
                               ([init, {**message, "message": {"id": "1", "model": "x", "usage": {}}}], "wrong_model"),
                               ([{**init, "model": "x"}], "wrong_model")):
            usage = bench.Usage()
            for event in events:
                usage.read(event)
            with mock.patch.object(usage, "totals", lambda: (dict.fromkeys(bench.TOKENS, 0), True)):
                self.assertEqual(bench.verdict(session, usage, 0, {"model": "m"})[0], status)

    def test_errors_are_clean_from_the_first_byte(self):
        """The harness can be cut off while the agent works, so the program looks at the file itself."""
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            agent = program(folder / "agent", """#!{python}
import json, sys, time
from pathlib import Path
sys.stdin.readline(); errors = Path({errors!r})
print("cannot read secretive/key", file=sys.stderr, flush=True)
for _ in range(200):
    if text := errors.read_text(): break
    time.sleep(0.05)
print(json.dumps({{"type": "seen", "clean": "secretive" not in text and "[private]" in text}}))
""", errors=str(folder / "agent-errors.txt"))
            session = SimpleNamespace(begin=lambda: None, active=lambda: 0, ended_by=None, submission=None)
            code = bench.run_agent([agent], dict(os.environ), folder, "x", session, bench.Usage(), folder / "transcript.jsonl",
                                   ["secretive"], {"active_s": 60, "fresh_tokens": 9})
            self.assertEqual((code, json.loads((folder / "transcript.jsonl").read_text())["clean"]), (0, True))

    def test_keys_are_private_words(self):
        with mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "made-up-value"}):
            self.assertIn("made-up-value", bench.private_terms())

    def test_names_of_the_benchmark_are_not_private(self):
        """A user can be called like a part of a model or like an engine."""
        terms = ["blender", "opus"]
        value = {"model": "claude-opus-5-6", "slot": "a-blender-1", "warm_up": "ok", "detail": "opus stopped",
                 "checks": [{"check": "blender part", "text": "by opus"}], "sha256": "opus"}
        self.assertEqual(bench.redact_all(value, terms), {
            **value, "detail": "[private] stopped", "sha256": "[private]",
            "checks": [{"check": "blender part", "text": "by [private]"}]})
        digest = "b1e0" + "0" * 60
        self.assertEqual(bench.redact_all({"files": {"a": digest}}, ["b1e0"]), {"files": {"a": digest}})
        line = json.dumps({"type": "assistant", "model": "claude-opus-5-6", "text": "opus"}) + "\n"
        self.assertEqual(json.loads(bench.redact_line(line, terms)),
                         {"type": "assistant", "model": "claude-opus-5-6", "text": "[private]"})
        # The name of a field is no excuse for a path or an address in it.
        for field in ("files", "scene", "id", "tools"):
            for text in ("/srv/opus/x", "opus@example.org"):
                self.assertNotIn("opus", bench.redact_line(json.dumps({field: [text, {"a": text}]}), terms))
        self.assertEqual(bench.redact_line("opus: no JSON\n", terms), "[private]: no JSON\n")

    def test_tokens(self):
        counts = {"inputTokens": 1, "cacheCreationInputTokens": 20, "cacheReadInputTokens": 300, "outputTokens": 4000}
        usage = bench.Usage()
        usage.read({"type": "result", "subtype": "success", "is_error": False, "modelUsage": {"m": counts}})
        values = {k: v["value"] for k, v in usage.metrics().items()}
        self.assertEqual(values, {"input": 1, "cache_creation": 20, "cache_read": 300, "output": 4000,
                                  "fresh": 4021, "processed": 4321})
        usage.read({"type": "result", "subtype": "error_during_execution", "is_error": True, "modelUsage": {"m": counts}})
        self.assertEqual({v["status"] for v in usage.metrics().values()}, {"not_measured"})
        self.assertNotIn(0, [v.get("value") for v in bench.Usage().metrics().values()])


class CampaignCase(Folder):
    fault = None  # What the check of the agent program finds

    def setUp(self):
        super().setUp()
        self.agent = program(self.root / "some-agent", "#!{python}\n")

    def plan(self, arms=("blender",), repeats=2, task=None):
        path = self.root / "block.json"
        path.write_text(json.dumps(task or block_task()))
        self.folder = self.root / "campaign"
        return self.main("plan", self.folder, "--tasks", path, "--arms", *arms, "--repeats", repeats)

    def main(self, *args):
        self.said = io.StringIO()
        with redirect_stdout(self.said), redirect_stderr(self.said):
            return bench.main([str(a) for a in args])

    def run_fake(self, results, *more):
        """Run with attempts that end as listed. An exception is raised instead."""
        results = iter(results)
        seen = []

        def attempt(campaign, slot, number, reason, folder, options, terms):
            seen.append((slot["slot"], number, reason))
            result = next(results)
            if isinstance(result, BaseException):
                raise result
            (folder / "transcript.jsonl").write_text("said")
            record = bench.base_record(campaign, slot, number, reason)
            record["metrics"] = bench.empty_metrics("fake")
            engine = engines.identity(slot["arm"], options.binaries[slot["arm"]])
            record["programs"] = {"engine": engine, "agent": engines.identity("agent", options.agent)}
            ran = {"sha256": engine["executable_sha256"]}
            record["environment"] = {"engine": {**ran, "mode": "resident", "sandboxed": True,
                                                "starts": [{**ran, "warm_up": "ok"}]}}
            with tempfile.TemporaryDirectory() as own:
                account = bench.agent_environment(Path(own))[1]
            record["agent"] = {"models": [campaign.rules["model"]], "account": account}
            return bench.finish_record(record, result, "fake", terms)
        command = functools.partial(bench.command_run, attempt=attempt)
        with mock.patch.object(bench, "command_run", command), \
                mock.patch.object(bench, "agent_fault", lambda program: self.fault):
            self.code = self.main("run", self.folder, "--blender", self.fake, "--agent", self.agent, *more)
        return seen

    def own_data(self):
        """A copy of the rules and prompts that a test may change."""
        data = self.root / "data"
        shutil.copytree(bench.DATA, data)
        patch = mock.patch.object(bench, "DATA", data)
        patch.start()
        self.addCleanup(patch.stop)
        return data

    def states(self):
        campaign = bench.Campaign(self.folder)
        campaign.verify()
        return [campaign.state(slot["slot"]) for slot in campaign.plan["slots"]]


class CampaignTest(CampaignCase):
    def setUp(self):
        super().setUp()
        patch = mock.patch.object(engines, "Engine", functools.partial(engines.Engine, sandboxed=False))
        patch.start()
        self.addCleanup(patch.stop)

    def test_resume_never_counts_twice(self):
        self.plan(repeats=3)
        self.assertEqual([s[0] for s in self.run_fake(["submitted"], "--count", 1)], ["block-blender-1"])
        self.assertEqual(self.states(), ["done", "open", "open"])
        self.assertEqual([s[0] for s in self.run_fake(["gave_up", "submitted"])], ["block-blender-2", "block-blender-3"])
        self.assertEqual(self.run_fake([]), [])
        self.assertEqual(self.states(), ["done"] * 3)

    def test_only_outside_faults_are_repeated_and_the_reason_stays(self):
        self.plan(repeats=2)
        first = self.run_fake(["api_error", "time_limit"])
        self.assertEqual([s[2] for s in first], [None, None])
        self.assertEqual(self.states(), ["retry", "done"])
        self.assertEqual(self.run_fake(["harness_error"]), [("block-blender-1", 2, "api_error: fake")])
        self.assertEqual(self.run_fake(["api_error"]), [("block-blender-1", 3, "harness_error: fake")])
        self.assertEqual(self.states(), ["exhausted", "done"])
        self.assertEqual(self.run_fake([]), [])
        started = [e for e in bench.Campaign(self.folder).events if e["event"] == "started"]
        self.assertEqual([e["retry_reason"] for e in started],
                         [None, None, "api_error: fake", "harness_error: fake"])

    def test_cut_off_run_is_recorded_as_interrupted(self):
        self.plan(repeats=2)
        with self.assertRaises(ZeroDivisionError):  # Like a kill: nothing is written any more.
            self.run_fake([ZeroDivisionError()])
        left = self.folder / "runs/block-blender-1/1/agent-errors.txt"
        left.write_text(f"cannot read {Path.home()}/settings")
        again = self.run_fake(["submitted", "submitted"])
        self.assertEqual(left.read_text(), "cannot read [private]/settings")
        self.assertEqual(again[0], ("block-blender-1", 2, "interrupted: the harness was cut off"))
        record = json.loads((self.folder / "runs/block-blender-1/1/record.json").read_text())
        self.assertEqual(record["status"], "interrupted")
        self.assertEqual(self.states(), ["done", "done"])

    def test_the_last_attempt_is_running_until_it_is_recovered(self):
        self.plan(repeats=1)
        self.run_fake(["api_error"]), self.run_fake(["api_error"])
        with self.assertRaises(ZeroDivisionError):
            self.run_fake([ZeroDivisionError()])
        self.assertEqual(self.states(), ["running"])
        self.assertEqual(self.run_fake([]), [])
        self.assertEqual(self.states(), ["exhausted"])
        self.assertEqual(bench.Campaign(self.folder).attempts("block-blender-1")[2]["finish"]["status"], "interrupted")

    def test_prompts_are_compared_before_every_attempt(self):
        data = self.own_data()
        self.plan(repeats=2)

        def finish(*args, real=bench.finish):
            real(*args)
            (data / "prompts/system.md").write_text("another prompt")
        with mock.patch.object(bench, "finish", finish):
            self.run_fake(["gave_up", "submitted"])
        self.assertEqual((self.code, self.states()), (1, ["done", "open"]))
        self.assertIn("system.md changed", self.said.getvalue())

    def test_a_power_cut_loses_no_result(self):
        self.plan(repeats=3)
        self.run_fake(["gave_up"], "--count", 1)
        ledger = self.folder / "ledger.jsonl"
        lines = ledger.read_bytes().splitlines(True)
        # The record was written, but only half of the last line.
        ledger.write_bytes(b"".join(lines[:-1]) + lines[-1][:40])
        self.assertEqual(self.main("status", self.folder), 1)
        self.assertIn("`run` repairs it", self.said.getvalue())
        self.assertEqual(self.run_fake(["submitted"], "--count", 1), [("block-blender-2", 1, None)])
        self.assertEqual(self.states(), ["done", "done", "open"])
        campaign = bench.Campaign(self.folder)
        repaired = [e for e in campaign.events if e["event"] == "repaired"]
        self.assertEqual([(e["removed_bytes"], e["removed_sha256"]) for e in repaired],
                         [(40, bench.sha256(lines[-1][:40]))])
        self.assertEqual(campaign.record("block-blender-1")["status"], "gave_up")

    def test_a_missing_login_uses_up_no_attempt(self):
        self.plan(repeats=1)
        self.fault = "the agent program is not signed in"
        self.assertEqual(self.run_fake([]), [])
        self.assertEqual((self.code, self.states()), (1, ["open"]))
        self.assertIn("not signed in", self.said.getvalue())
        self.assertEqual(len(bench.Campaign(self.folder).events), 1)
        for signed_in in (True, False):
            agent = program(self.root / "agent", AGENT, steps=[], model="m", fail="", signed_in=signed_in, more=[])
            with mock.patch.dict(os.environ):
                os.environ.pop("ANTHROPIC_API_KEY", None), os.environ.pop("CLAUDE_CODE_OAUTH_TOKEN", None)
                self.assertEqual(bench.agent_fault(str(agent)) is None, signed_in)
        self.assertIn("not found", bench.agent_fault(str(self.root / "nothing")))

    def test_changes_are_found(self):
        def drop_line(folder):
            lines = (folder / "ledger.jsonl").read_bytes().splitlines(True)
            (folder / "ledger.jsonl").write_bytes(b"".join(lines[:1] + lines[3:]))

        def edit(name, old, new):
            def change(folder):
                path = folder / name
                text = path.read_text()
                self.assertIn(old, text)
                path.write_text(text.replace(old, new, 1))
            return change

        def remove_record(folder):
            (folder / "runs/block-blender-1/1/record.json").unlink()

        def stray(folder):
            (folder / "runs/block-blender-2/2").mkdir(parents=True)

        def new_file(folder):
            (folder / "runs/block-blender-2/1/extra.txt").write_text("x")
        self.plan(repeats=2)
        self.run_fake(["gave_up", "submitted"])
        kept = {p: p.read_bytes() for p in self.folder.rglob("*") if p.is_file()}
        for name, change in {
                "dropped run": drop_line, "record": edit("runs/block-blender-1/1/record.json", "gave_up", "submitted"),
                "ledger": edit("ledger.jsonl", "gave_up", "api_error"), "plan": edit("plan.json", '"repeats": 2', '"repeats": 1'),
                "rules": edit("rules.json", "0.9", "0.99"), "task": edit("tasks/block.json", '"tol"', '"tol" '),
                "missing record": remove_record, "attempt without a line": stray, "new file": new_file,
                "file of a run": edit("runs/block-blender-2/1/transcript.jsonl", "said", "sold")}.items():
            with self.subTest(name):
                change(self.folder)
                self.assertEqual(self.main("status", self.folder), 1)
                for path, data in kept.items():
                    path.write_bytes(data)
                (self.folder / "runs/block-blender-2/1/extra.txt").unlink(missing_ok=True)
                if (extra := self.folder / "runs/block-blender-2/2").exists():
                    extra.rmdir()
                self.assertEqual(self.main("status", self.folder), 0)

    def test_an_attempt_has_one_start_and_one_end(self):
        self.plan(repeats=2)
        self.run_fake(["submitted"], "--count", 1)
        ledger = self.folder / "ledger.jsonl"
        kept, campaign = ledger.read_bytes(), bench.Campaign(self.folder)
        lines = [json.loads(line) for line in kept.splitlines()]
        start, end = lines[-2], lines[-1]
        self.assertEqual((start["event"], end["event"]), ("started", "finished"))
        other = {"slot": "block-blender-2"}
        for name, more in {"second end": [end], "start after the end": [{**start, "attempt": 2}],
                           "end without a start": [{**end, **other}], "two starts": [{**start, **other}] * 2,
                           "start of a later attempt": [{**start, **other, "attempt": 2}],
                           "unknown run": [{**start, "slot": "x"}], "unknown line": [{"event": "x"}],
                           "second plan": [lines[0]], "other engine": [lines[1]]}.items():
            with self.subTest(name):
                # By hand, with a right chain of hashes.
                head, data = campaign.head, kept
                for event in more:
                    line = json.dumps({**event, "previous": head}).encode()
                    head, data = bench.sha256(line), data + line + b"\n"
                ledger.write_bytes(data)
                with self.assertRaises(bench.LedgerError):
                    bench.Campaign(self.folder)
                ledger.write_bytes(kept)
                writer = bench.Campaign(self.folder)
                with self.assertRaises(bench.LedgerError):
                    for event in more:
                        writer.append(**{k: v for k, v in event.items() if k not in ("time", "previous")})
                ledger.write_bytes(kept)

    def test_every_state_and_every_line(self):
        """The whole table of `moved`, also through a real ledger. None: the line is refused."""
        again = json.loads((bench.DATA / "rules.json").read_text())["retryable"]
        results = ["submitted", "gave_up", "time_limit", "token_limit", "revision_limit", "overran", "agent_error"]
        ways = {"open": [], "running": [None], "retry": ["api_error"], "done": ["submitted"],
                "running again": ["api_error", None], "retry again": ["api_error", "interrupted"],
                "done again": ["api_error", "gave_up"], "last running": ["api_error", "interrupted", None],
                "exhausted": ["api_error", "interrupted", "harness_error"]}
        after = {("open", "started"): "running", ("retry", "started"): "running",
                 ("retry again", "started"): "running"}
        for state in ("running", "running again", "last running"):
            after |= {(state, status): "done" for status in results}
            after |= {(state, status): "exhausted" if state == "last running" else "retry" for status in again}
        self.plan(repeats=1)
        ledger, slot = self.folder / "ledger.jsonl", "block-blender-1"
        empty = ledger.read_bytes()

        def line(campaign, what, number):
            end = {} if what == "started" else {"status": what}
            campaign.append("finished" if end else what, slot=slot, attempt=number, **end)
        for way, ends in ways.items():
            ledger.write_bytes(empty)
            campaign = bench.Campaign(self.folder)
            for number, end in enumerate(ends, 1):
                line(campaign, "started", number)
                if end:
                    line(campaign, end, number)
            state, kept, tries = campaign.state(slot), ledger.read_bytes(), len(ends)
            self.assertEqual(state, way.replace(" again", "").replace("last ", ""))
            for what in ("started", *results, *again, "unknown"):
                right = tries + (what == "started")
                for number in range(5):
                    with self.subTest(way, line=what, attempt=number):
                        expected = after.get((way, what)) if number == right else None
                        ledger.write_bytes(kept)
                        campaign = bench.Campaign(self.folder)
                        if expected:
                            line(campaign, what, number)
                        else:
                            with self.assertRaises(bench.LedgerError):
                                line(campaign, what, number)
                            self.assertEqual(ledger.read_bytes(), kept)
                        self.assertEqual(bench.Campaign(self.folder).state(slot), expected or state)

    def test_an_unknown_status_is_refused(self):
        self.plan(repeats=1)
        slot, ledger = "block-blender-1", self.folder / "ledger.jsonl"
        bench.Campaign(self.folder).append("started", slot=slot, attempt=1, retry_reason=None)
        kept = ledger.read_bytes()
        for status in ("unknown", "Submitted", "submitted ", "done", "", None, ["submitted"]):
            with self.subTest(status):
                campaign = bench.Campaign(self.folder)
                end = {"event": "finished", "slot": slot, "attempt": 1, "status": status}
                with self.assertRaisesRegex(bench.LedgerError, "the status is"):
                    campaign.append(**end)
                self.assertEqual(ledger.read_bytes(), kept)
                # By hand, with a right chain of hashes.
                ledger.write_bytes(kept + json.dumps({**end, "previous": campaign.head}).encode() + b"\n")
                with self.assertRaisesRegex(bench.LedgerError, "the status is"):
                    bench.Campaign(self.folder)
                ledger.write_bytes(kept)

    def stopped(self, place, torn):
        """Run until the write number `place` is done, and stop there like a kill. With `torn`, a
        line of the ledger that was just written reaches the disk only by half. Returns whether
        the run got that far, and whether it left half a line."""
        class Kill(BaseException):
            pass
        ledger = self.folder / "ledger.jsonl"
        left, seen = place, ledger.read_bytes()

        def sync(descriptor):  # The real one is slow, and no power is cut here.
            pass

        def counted(real):
            def write(*args, **more):
                nonlocal left, seen
                made = real(*args, **more)
                left, before, seen = left - 1, seen, ledger.read_bytes()
                if left == 0:
                    raise Kill(real is sync and seen != before)
                return made
            return write
        with mock.patch.object(os, "fsync", counted(sync)), mock.patch.object(os, "replace", counted(os.replace)), \
                mock.patch.object(Path, "mkdir", counted(Path.mkdir)), \
                mock.patch.object(Path, "write_text", counted(Path.write_text)):
            try:
                self.run_fake(["gave_up"])
            except Kill as stop:
                if torn and (appended := stop.args[0]):
                    ledger.write_bytes(seen[:-(len(seen.splitlines()[-1]) // 2)])
                return True, torn and appended
        return False, False

    def stop_everywhere(self, torn):
        """Stop after every write, and during the recovery after every write again."""
        self.plan(repeats=1)
        slot, kept = "block-blender-1", self.root / "kept"
        self.folder.rename(kept)
        seen = set()
        for first in range(1, 100):
            for second in range(1, 100):
                shutil.rmtree(self.folder, ignore_errors=True)
                shutil.copytree(kept, self.folder)
                reached, tears = self.stopped(first, torn)
                got_it = (self.folder / f"runs/{slot}/1/record.json").is_file()
                again, more = self.stopped(second, torn) if reached else (False, False)
                with self.subTest(first=first, second=second):
                    for _ in range(3):
                        self.run_fake(["gave_up"])
                        self.assertEqual(self.code, 0, self.said.getvalue())
                        if self.states() == ["done"]:
                            break
                    campaign = bench.Campaign(self.folder)
                    ends = tuple(a["finish"]["status"] for a in campaign.attempts(slot))
                    self.assertEqual(campaign.state(slot), "done")
                    if got_it:  # A result that reached the disk is the one that counts.
                        self.assertEqual(ends, ("gave_up",))
                    self.assertEqual(sum(e["event"] == "repaired" for e in campaign.events), tears + more)
                    seen.add(ends)
                if not again:
                    break
            if not reached:
                break
        self.assertFalse(reached, "the run has more writes than the test tries")
        self.assertGreater(first, 10)
        self.assertEqual(seen, {("interrupted",) * n + ("gave_up",) for n in range(3)})

    def test_a_stop_after_any_write_loses_and_repeats_nothing(self):
        self.stop_everywhere(torn=False)

    def test_a_stop_within_a_line_of_the_ledger_loses_and_repeats_nothing(self):
        self.stop_everywhere(torn=True)

    def test_a_record_of_another_plan_or_start_is_refused(self):
        """A practice run must not become the result of a benchmark, neither in a recovery nor later."""
        for other in ("plan", "start", "copy"):
            with self.subTest(other):
                shutil.rmtree(self.root / "campaign", ignore_errors=True)
                self.plan(repeats=1)
                if other != "plan":  # The same plan, run twice.
                    shutil.copytree(self.folder, self.root / "copy")
                clock = mock.patch.object(bench, "now", lambda: "2026-01-01T00:00:00+00:00")
                with clock:
                    self.run_fake(["submitted"])
                self.folder.rename(self.root / f"first-{other}")
                if other != "plan":
                    (self.root / "copy").rename(self.folder)
                else:
                    self.plan(repeats=2)
                with self.assertRaises(ZeroDivisionError), clock if other == "copy" else nullcontext():
                    self.run_fake([ZeroDivisionError()])
                if other == "copy":  # The same second and the same line before. Only the random number differs.
                    one, two = (bench.Campaign(folder).attempts("block-blender-1")[0]
                                for folder in (self.root / "first-copy", self.folder))
                    self.assertEqual((one["time"], one["previous"]), (two["time"], two["previous"]))
                attempt, ledger = self.folder / "runs/block-blender-1/1", self.folder / "ledger.jsonl"
                own, kept = self.root / f"own-{other}", ledger.read_bytes()
                attempt.rename(own)
                shutil.copytree(self.root / f"first-{other}/runs/block-blender-1/1", attempt)
                self.run_fake(["submitted"])
                self.assertEqual((self.code, ledger.read_bytes()), (1, kept), self.said.getvalue())
                self.assertIn("belongs to another plan or start", self.said.getvalue())
                # Nor does a ledger count that took it in.
                campaign, data = bench.Campaign(self.folder), (attempt / "record.json").read_bytes()
                campaign.append("finished", slot="block-blender-1", attempt=1, status="submitted", detail="",
                                record_sha256=bench.sha256(data))
                with self.assertRaisesRegex(bench.LedgerError, "belongs to another plan or start"):
                    bench.Campaign(self.folder).verify()
                # With its own folder the attempt is recovered.
                ledger.write_bytes(kept)
                shutil.rmtree(attempt), own.rename(attempt)
                self.run_fake(["submitted"] * 2)
                self.assertEqual((self.code, set(self.states())), (0, {"done"}))

    def benchmark(self):
        """A small one with both arms. Only its order matters here."""
        self.folder = self.root / "campaign"
        (self.own_data() / "arms/symplect3d.md").write_text("guide")
        files = bench.campaign_files({"block": json.dumps(block_task()).encode()}, engines.ARMS)
        slots = bench.slots_for(["block"], engines.ARMS, 3)
        bench.Campaign.create(self.folder, {"campaign": "c", "purpose": "benchmark", "commit": "x", "slots": slots}, files)
        return [slot["slot"] for slot in slots]

    def test_a_benchmark_stops_at_an_arm_that_cannot_run(self):
        slots = self.benchmark()
        self.assertEqual(slots[:3], ["block-symplect3d-1", "block-blender-1", "block-blender-2"])
        both = ("--symplect3d", self.fake)
        self.assertEqual(self.run_fake(["submitted"] * 6), [])
        self.assertEqual((self.code, self.states()), (1, ["open"] * 6))
        self.assertIn("keeps the order of its plan", self.said.getvalue())
        self.assertEqual(len(self.run_fake(["api_error", "submitted"], "--count", 2, *both)), 2, self.said.getvalue())
        # A repeat of the missing arm is not passed over either.
        self.assertEqual(self.run_fake(["submitted"] * 6), [])
        self.assertEqual(self.states(), ["retry", "done"] + ["open"] * 4)
        seen = self.run_fake(["submitted"] * 5, *both)
        self.assertEqual([(s[0], s[1]) for s in seen], [(slots[0], 2)] + [(slot, 1) for slot in slots[2:]])
        self.assertEqual((self.code, self.states()), (0, ["done"] * 6))

    def test_first_starts_follow_the_plan(self):
        slots = self.benchmark()
        ledger = self.folder / "ledger.jsonl"
        campaign, kept = bench.Campaign(self.folder), ledger.read_bytes()
        event = {"event": "started", "slot": slots[1], "attempt": 1, "retry_reason": None}
        with self.assertRaisesRegex(bench.LedgerError, "the plan puts first"):
            campaign.append(**event)
        ledger.write_bytes(kept + json.dumps({**event, "previous": campaign.head}).encode() + b"\n")
        with self.assertRaisesRegex(bench.LedgerError, "the plan puts first"):
            bench.Campaign(self.folder)

    def test_the_login_stays_the_same_in_a_campaign(self):
        secret = {"ANTHROPIC_API_KEY": "made-up-key", "CLAUDE_CODE_OAUTH_TOKEN": "made-up-token"}
        self.plan(repeats=2)
        with mock.patch.dict(os.environ):
            for name in secret:
                os.environ.pop(name, None)
            with mock.patch.dict(os.environ, ANTHROPIC_API_KEY=secret["ANTHROPIC_API_KEY"]):
                self.run_fake(["gave_up"], "--count", 1)
            for other in ({}, {"CLAUDE_CODE_OAUTH_TOKEN": secret["CLAUDE_CODE_OAUTH_TOKEN"]}):
                with mock.patch.dict(os.environ, other):
                    self.assertEqual(self.run_fake(["gave_up"]), [])
                self.assertEqual((self.code, self.states()), (1, ["done", "open"]))
                self.assertIn("the login is not the one", self.said.getvalue())
            with mock.patch.dict(os.environ, ANTHROPIC_API_KEY="another made-up-key"):
                self.assertEqual(len(self.run_fake(["gave_up"])), 1)
        self.assertEqual(bench.Campaign(self.folder).pins()["login"], "api_key")
        for path in self.folder.rglob("*.json*"):
            self.assertNotIn("made-up", path.read_text())

    def test_programs_stay_the_same_in_a_campaign(self):
        self.plan(repeats=3)
        self.run_fake(["gave_up"], "--count", 1)
        for path in (self.fake, self.agent):
            kept = path.read_bytes()
            path.write_bytes(kept + b"\n")
            self.assertEqual(self.run_fake([]), [])
            self.assertEqual((self.code, self.states()), (1, ["done", "open", "open"]))
            self.assertIn("not the one that the campaign started with", self.said.getvalue())
            path.write_bytes(kept)
        self.assertEqual(len(self.run_fake(["submitted", "submitted"])), 2)

    def test_one_runner_at_a_time(self):
        self.plan()
        with bench.Campaign.locked(self.folder):
            self.run_fake([])
        self.assertIn("another process", self.said.getvalue())
        self.assertEqual(self.code, 1)

    def test_an_arm_that_cannot_run_is_not_measured(self):
        self.plan(arms=("symplect3d", "blender"), repeats=1)
        self.run_fake(["submitted"])
        record = json.loads((self.folder / "not-measured/block-symplect3d-1.json").read_text())
        self.assertEqual(record["status"], "not_measured")
        self.assertNotIn('"value"', json.dumps(record["metrics"]))
        self.assertEqual(sorted(self.states()), ["done", "open"])

    def test_benchmark_tasks_cannot_be_planned_by_halves(self):
        task = {**block_task(), "purpose": "benchmark"}
        with self.assertRaises(SystemExit):
            self.plan(arms=engines.ARMS, repeats=3, task=task)
        files = bench.campaign_files({"block": b"{}"}, engines.ARMS)
        files.update({name: b"" for arm in engines.ARMS for name in (f"{arm}.md", bench.speed_scene(arm).name)})
        slots = bench.slots_for(["block"], engines.ARMS, 3)
        problems, hidden = bench.plan_problems(files, slots)
        self.assertEqual((len(problems), hidden), (6 + len(bench.sealed_tasks(files["hidden.json"])), set()))
        self.assertEqual(len(bench.plan_problems(files, slots[1:])[0]), len(problems) + 1)

    def test_order_alternates(self):
        first = [s["arm"] for s in bench.slots_for(["a", "b"], ["x", "y"], 2)][::2]
        self.assertEqual(first, ["x", "y", "y", "x"])


class WholeRunTest(CampaignCase):
    def go(self, steps, model=None, fail="", more=(), started=None, binary=None, **limits):
        """`started` is called when the attempt has its line in the ledger, but did nothing yet."""
        task = block_task()
        task["limits"].update(limits)
        self.plan(repeats=1, task=task)
        rules = geometry.load_json(bench.DATA / "rules.json")
        agent = program(self.root / "agent", AGENT, steps=steps, model=model or rules["model"], fail=fail,
                        signed_in=True, more=list(more))

        def append(campaign, event, real=bench.Campaign.append, **data):
            real(campaign, event, **data)
            if event == "started" and started:
                started()
        warm = json.dumps(GOOD), engines.request_for(task, [("hero", "final")], "preview", [64, 48], 1)
        with mock.patch.object(engines, "Engine", functools.partial(engines.Engine, sandboxed=False)), \
                mock.patch.object(bench, "warm_up", lambda *_: warm), mock.patch.object(bench.Campaign, "append", append):
            self.assertEqual(self.main("run", self.folder, "--blender", binary or self.fake, "--agent", agent), 0,
                             self.said.getvalue())
        self.out = self.folder / "runs/block-blender-1/1"
        return json.loads((self.out / "record.json").read_text())

    def test_from_plan_to_packet(self):
        record = self.go([(json.dumps(WIDE), "preview"), (json.dumps(GOOD), "submit")])
        self.assertEqual(record["status"], "submitted", record["detail"])
        metrics = record["metrics"]
        self.assertEqual(metrics["revisions"]["value"], 2)
        self.assertEqual(metrics["tokens"]["fresh"]["value"], 250)
        self.assertEqual(metrics["tokens"]["cache_read"]["value"], 3000)
        for name in ("time_to_submission", "active_time", "engine_time", "final_render", "engine_peak_memory", "engine_warm_up"):
            self.assertGreater(metrics[name]["value"], 0, name)
        previews = metrics["previews"]
        self.assertEqual((previews["first"]["runs"], previews["later"]["runs"], previews["failed"]), (0, 1, 0))
        self.assertEqual({r["status"] for r in record["submission"]["checks"]}, {"pass"})
        self.assertEqual(len(list((self.out / "revisions").iterdir())), 2)
        # No text of the run names the user, and the log drops addresses and pictures.
        for path in self.folder.rglob("*"):
            if path.suffix in (".json", ".jsonl", ".md", ".txt"):
                text = path.read_text()
                self.assertNotIn(str(Path.home()), text, path.name)
                self.assertNotIn("someone@example.org", text, path.name)
        self.assertIn("[picture]", (self.out / "transcript.jsonl").read_text())

        packet = self.root / "packet"
        made = judge.make_packet(bench.Campaign(self.folder), packet)
        event = bench.Campaign(self.folder).events[-1]
        digest = event["key_sha256"]
        html = (packet / "index.html").read_text()
        for word in ("symplect3d", "blender", "fake", "campaign", getpass.getuser() + "/"):
            self.assertNotIn(word, html.lower())
        self.assertIn(digest, html)
        self.assertEqual(sorted(p.name for p in packet.iterdir()), ["images", "index.html", "packet.json"])
        pictures = list((packet / "images").iterdir())
        self.assertEqual(len(pictures), 3 + 3 + 1 + 1)
        for path in pictures:
            data = path.read_bytes()
            for chunk in (b"tEXt", b"iTXt", b"zTXt", b"tIME", b"eXIf"):
                self.assertNotIn(chunk, data)
        key = json.loads((self.root / "packet-key.json").read_text())
        self.assertEqual(len(key["codes"]), 4)
        self.assertEqual(digest, bench.file_hash(self.root / "packet-key.json"))
        self.assertEqual((event["packet_sha256"], len(event["files"])), (made, 9))
        for word in ("symplect3d", "blender"):
            self.assertNotIn(word, (packet / "packet.json").read_text().lower())
        judge.check_packet(packet, made)
        with self.assertRaises(judge.Refused):
            judge.make_packet(bench.Campaign(self.folder), packet)
        # Neither a changed picture nor changed code gets into a packet.
        with mock.patch.object(bench, "ROOT", self.root), self.assertRaises(OSError):
            judge.make_packet(bench.Campaign(self.folder), self.root / "other")
        picture = self.out / "submission/images/hero_final.png"
        kept = picture.read_bytes()
        picture.write_bytes((self.out / "submission/images/hero_lighting.png").read_bytes() + b"x")
        with self.assertRaises(bench.LedgerError):
            judge.make_packet(bench.Campaign(self.folder), self.root / "other")
        picture.write_bytes(kept)

        with mock.patch.object(engines, "Engine", functools.partial(engines.Engine, sandboxed=False)):
            replay = ("replay", self.folder, "block-blender-1", "--blender", self.fake)
            self.assertEqual(self.main(*replay), 0, self.said.getvalue())
            # The scene is compared before it runs, and not only with what `verify` saw.
            scene = next((self.out / "submission").glob("scene.*"))
            kept = scene.read_bytes()

            def exchange(campaign, real=bench.Campaign.verify):
                real(campaign)
                scene.write_bytes(kept + b" ")
            with mock.patch.object(bench.Campaign, "verify", exchange), \
                    mock.patch.object(engines, "Engine", side_effect=AssertionError("it ran")):
                self.assertEqual(self.main(*replay), 1)
            self.assertIn("Nothing was run", self.said.getvalue())
            scene.write_bytes(kept)
            self.fake.write_bytes(self.fake.read_bytes().replace(b"0, 255)", b"9, 255)"))
            self.assertEqual(self.main(*replay), 1)
            for name, state in (("engine", "DIFFERENT"), ("hero final", "DIFFERENT"), ("meshes", "identical")):
                self.assertIn(f"{name}: {state}", self.said.getvalue())

    def test_a_submission_is_read_as_it_was_recorded(self):
        self.go([(json.dumps(GOOD), "submit")])
        picture = self.out / "submission/images/hero_final.png"

        def exchange(campaign, real=bench.check_code):  # After every file was verified.
            real(campaign)
            picture.write_bytes(geometry.png_bytes(geometry.parse_png(picture.read_bytes()) // 2))
        with mock.patch.object(bench, "check_code", exchange), self.assertRaisesRegex(judge.Refused, "of its record"):
            judge.make_packet(bench.Campaign(self.folder), self.root / "packet")

    def small(self):
        """The picture of the reference takes seconds and is tested in the run above."""
        return mock.patch.object(bench, "reference_sheet", lambda *a: np.zeros((8, 8, 3), np.uint8))

    def test_the_engine_that_ran_is_the_one_of_the_ledger(self):
        kept = self.fake.read_bytes()
        link, other = self.root / "link", self.root / "other"
        link.symlink_to(self.fake)
        other.write_bytes(kept + b"#"), other.chmod(0o755)

        def replace():
            self.fake.write_bytes(kept + b"#")

        def relink():
            link.unlink(), link.symlink_to(other)

        def verdict(*args, real=bench.verdict):
            replace()
            return real(*args)
        work = [(json.dumps(GOOD), "submit")]
        with self.small(), mock.patch.object(bench, "LAST_WORDS_S", 1):
            for name, more, patch in (("before", {"started": replace}, {}), ("meanwhile", {}, {"verdict": verdict})):
                with self.subTest(name), mock.patch.multiple(bench, **patch or {"verdict": bench.verdict}):
                    record = self.go(work, **more)
                    self.assertEqual(record["status"], "harness_error", record["detail"])
                    self.assertRegex(record["detail"], "engine changed|other programs")
                self.fake.write_bytes(kept)
                self.folder.rename(self.root / f"done-{name}")
            record = self.go(work, started=relink, binary=link)
        self.assertEqual(record["status"], "submitted", record["detail"])
        self.assertEqual({record["environment"]["engine"]["sha256"], record["programs"]["engine"]["executable_sha256"]},
                         {engines.file_hash(self.fake)})

    def test_every_start_of_the_engine_is_compared(self):
        """Another program runs for one start only. Before and after the attempt all is as planned."""
        kept = self.fake.read_bytes()

        def resident(engine, *args, real=engines.Engine._resident):
            first = engine.child is None and engine.count > 1
            if first:
                self.fake.write_bytes(kept + b"#")
            made = real(engine, *args)
            self.fake.write_bytes(kept)
            if engine.count == 1:  # The process dies after its warm-up, so that there is a second start.
                engine.close()
            return made
        with self.small(), mock.patch.object(engines.Engine, "_resident", resident):
            record = self.go([(json.dumps(GOOD), "submit")])
        self.assertEqual(record["status"], "harness_error", record["detail"])
        self.assertIn("another engine ran", record["detail"])
        self.assertIn(bench.sha256(kept + b"#"), [s["sha256"] for s in record["environment"]["engine"]["starts"]])

    def test_prompts_come_from_the_plan(self):
        data = self.own_data()

        def change():
            for name in ("prompts/system.md", "prompts/task.md", "arms/blender.md"):
                (data / name).write_text("CHANGED LATER")
        with self.small():
            record = self.go([(json.dumps(WIDE), "check")], started=change)
        self.assertEqual(record["status"], "gave_up", record["detail"])
        self.assertNotIn("CHANGED LATER", (self.out / "prompt.md").read_text())
        self.assertEqual(record["agent"]["system_prompt_sha256"], record["files"]["system.md"])

    def test_a_user_called_like_the_model(self):
        with self.small(), mock.patch.object(getpass, "getuser", lambda: "opus"):
            record = self.go([(json.dumps(GOOD), "submit")])
        model = geometry.load_json(bench.DATA / "rules.json")["model"]
        self.assertIn("opus", model)
        self.assertEqual((record["status"], record["agent"]["model"], record["agent"]["models"]),
                         ("submitted", model, [model]))
        first = json.loads((self.out / "transcript.jsonl").read_text().splitlines()[0])
        self.assertEqual((first["model"], "someone@" in first["note"]), (model, False))

    def test_ends_without_a_submission(self):
        cases = {
            "gave_up": ([(json.dumps(WIDE), "submit")], {}), "api_error": ([], {"fail": "overloaded"}),
            "agent_error": ([], {"fail": "Prompt is too long"}),
            "overran": ([(json.dumps(GOOD), "submit")], {"fail": "HANG"}),
            "wrong_model": ([(json.dumps(GOOD), "submit")], {"model": "other"}),
            "token_limit": ([(json.dumps(GOOD), "submit")], {"fresh_tokens": 249}),
            "time_limit": ([("SLEEP", "check")], {"active_s": 1})}
        cases["wrong_model again"] = [(json.dumps(GOOD), "submit")], {"more": ["claude-small"]}
        for status, (steps, more) in cases.items():
            with self.subTest(status), self.small(), mock.patch.object(bench, "LAST_WORDS_S", 1):
                record = self.go(steps, **more)
                self.assertEqual(record["status"], status.split()[0], record["detail"])
                self.folder.rename(self.root / f"done-{status}")

    def test_the_agent_sees_nothing_personal(self):
        rules = geometry.load_json(bench.DATA / "rules.json")
        command = bench.agent_command("agent", rules, "SYSTEM", self.root / "s")
        value = dict(zip(command, command[1:]))
        self.assertEqual((value["--model"], value["--effort"]), (rules["model"], rules["effort"]))
        self.assertEqual((value["--tools"], value["--setting-sources"]), ("Read,Write,Edit", ""))
        for flag in ("--restricted", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence"):
            self.assertIn(flag, command)
        self.assertIn("SYSTEM", value["--system-prompt"])
        with mock.patch.dict(os.environ, {"SECRET_THING": "x", "ANTHROPIC_API_KEY": "k"}):
            env, account = bench.agent_environment(self.root)
        self.assertEqual((account, "SECRET_THING" in env), ("api_key", False))
        self.assertEqual(list(Path(env["CLAUDE_CONFIG_DIR"]).iterdir()), [])
        for name in ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "CLAUDE_CODE_DISABLE_AUTO_MEMORY"):
            self.assertEqual(env[name], "1")

    def test_both_arms_read_the_same_task(self):
        task = geometry.load_task(PRACTICE)
        objects = geometry.reference(task)
        results = geometry.check_geometry(task, objects, geometry.silhouettes(task, objects))
        text = bench.task_prompt((bench.DATA / "prompts/task.md").read_text(), task, results, "ENGINE TEXT")
        for word in ("blender", "symplect3d", "{"):
            self.assertNotIn(word, text.lower())
        self.assertIn("base width: 0.398 to 0.402", text)


class SpeedTest(Folder):
    def test_both_modes_and_program_size(self):
        scene = '[["slab", [0, 0, 0], [1, 1, 1.@EDIT@]]]'.replace("1.@", "@")
        request = engines.request_for(block_task(), [("hero", "draft")], "preview", [64, 48], 1, meshes=False)
        for mode in engines.MODES:
            def made(mode):
                own = Path(tempfile.mkdtemp(dir=self.root))
                return engines.Engine("symplect3d", mode, own, self.fake, False)
            row = bench.speed_rows(made, mode, "draft", scene, request, 3, 60)
            self.assertEqual((row["first"]["runs"], row["later"]["runs"], row["failed"]), (1, 2, 0))
            self.assertGreater(row["peak_memory"]["value"], 1_000_000)
            broken = bench.speed_rows(made, mode, "draft", "nonsense @EDIT@", request, 2, 60)
            self.assertEqual((broken["failed"], broken["first"]["median"]["status"]), (2, "not_measured"))
            # An exit status of 0 is no picture.
            blank = bench.speed_rows(made, mode, "draft", "BLANK @EDIT@", request, 2, 60)
            self.assertEqual((blank["failed"], blank["first"]["median"]["status"]), (2, "not_measured"))
        size = engines.install_size("symplect3d", self.fake)
        self.assertEqual(size["executable"]["value"], self.fake.stat().st_size)

    def test_the_built_in_scene_needs_both_pictures(self):
        text = """#!{python}
import sys
sys.path.insert(0, {scripts!r})
from pathlib import Path
import numpy as np
import model_geometry as g
out = Path(sys.argv[sys.argv.index("--out") + 1]); out.mkdir()
image = np.zeros((48, 64, 3), np.uint8); image[:20] = 200
for name in {names!r}: (out / f"{{name}}_0000.png").write_bytes(g.png_bytes(image))
"""
        for names, failed in (([], 2), (["beauty"], 2), (["beauty", "clay"], 0)):
            row = bench.builtin_rows(program(self.root / "render", text, names=names), [64, 48], 2)
            self.assertEqual(row["failed"], failed, names)
            self.assertEqual(row["samples"], 1)

    def test_an_arm_without_the_contract_is_not_measured(self):
        old = program(self.root / "old", "#!{python}\nimport sys\nsys.exit(2)\n")
        with mock.patch.object(bench, "builtin_rows", lambda *a: bench.speed_rows(
                lambda m: engines.Engine("symplect3d", m, self.root / "x", self.fake, False),
                "process", "built-in", '[["a", [0, 0, 0], [1, 1, 1]]]',
                engines.request_for(block_task(), [], "preview", [64, 48], 1), 1, 60)), redirect_stdout(io.StringIO()):
            self.assertEqual(bench.main(["speed", "symplect3d", "--symplect3d", str(old), "--json", str(self.root / "s.json")]), 0)
        report = json.loads((self.root / "s.json").read_text())
        self.assertEqual([r["first"]["median"]["status"] for r in report["rows"]], ["not_measured"] * 4 + ["measured"])
        self.assertNotIn("samples", report)
        self.assertEqual([r["samples"] for r in report["rows"]], [16] * 4 + [1])


class JudgeTest(Folder):
    """Judge made-up records. The values are test data, not results."""

    def setUp(self):
        super().setUp()
        self.data = self.root / "data"
        (self.data / "tasks").mkdir(parents=True)
        self.names = ["one", "two", "three"]
        files = {}
        for name in self.names:
            files[name] = json.dumps({**block_task(), "id": name, "purpose": "benchmark", "nonce": "0" * 32}).encode()
        for name in self.names[:2]:
            (self.data / "tasks" / f"{name}.json").write_bytes(files[name])
        self.files = files
        (self.data / "hidden.json").write_text(json.dumps(
            {"schema_version": 1, "sealed": [{"label": "h", "sha256": bench.sha256(files["three"])}]}))
        patch = mock.patch.object(bench, "DATA", self.data)
        patch.start()
        self.addCleanup(patch.stop)
        self.rules = (SCRIPTS.parent / "benchmarks/modeling/rules.json").read_bytes()
        (self.data / "rules.json").write_bytes(self.rules)
        for name in ("speed", "arms", "prompts"):
            (self.data / name).mkdir()
        for name in ("system.md", "task.md"):
            (self.data / "prompts" / name).write_text("prompt")
        (self.data / "speed/speed_blocks.json").write_text("{}")
        shutil.copy(engines.ADAPTER, self.data / "arms")
        for arm in engines.ARMS:
            (self.data / f"arms/{arm}.md").write_text("guide"), bench.speed_scene(arm).write_text("scene")

    def report(self, ours=None, theirs=None, by_task=None, rate=None, retried=(), until=None, purpose="benchmark",
               omit=(), slots=None):
        """`ours` and `theirs` are (time, fresh, revisions) or a status, for each repeat. The
        run `until` and all after it are still open. The plan lacks the files of `omit`."""
        folder = Path(tempfile.mkdtemp(dir=self.root)) / "campaign"
        slots = slots or bench.slots_for(self.names, list(engines.ARMS), 3)
        campaign = bench.Campaign.create(
            folder, {"campaign": "c", "purpose": purpose, "commit": "x", "slots": slots},
            {n: d for n, d in bench.campaign_files(self.files, engines.ARMS).items() if n not in omit})
        key, ratings = {"schema_version": 1, "campaign": "c", "codes": {}}, {}
        for name in ("symplect3d", "blender", "agent"):
            campaign.pin(name, {"executable_sha256": name})
        campaign.pin("login", "api_key")
        plain = {"symplect3d": ours or [(50, 500, 2)] * 3, "blender": theirs or [(100, 1000, 5)] * 3}
        for slot in slots:
            if slot["slot"] == until:
                break
            result = (by_task or {}).get((slot["task"], slot["arm"]), plain[slot["arm"]])[slot["repeat"] - 1]
            rows = ["api_error"] * (slot["slot"] in retried) + (result if isinstance(result, list) else [result])
            for number, value in enumerate(rows, 1):
                campaign.append("started", slot=slot["slot"], attempt=number, retry_reason=None)
                campaign.directory(slot["slot"], number).mkdir(parents=True)
                record = bench.base_record(campaign, slot, number, None)
                record["metrics"] = bench.empty_metrics("made up")
                record["programs"] = {"engine": campaign.pins()[slot["arm"]], "agent": campaign.pins()["agent"]}
                record["agent"] = {"models": [campaign.rules["model"]], "account": "api_key"}
                start = {"sha256": slot["arm"], "warm_up": "ok"}
                record["environment"] = {"engine": {"mode": "resident", "sandboxed": True, "sha256": slot["arm"],
                                                    "starts": [start, dict(start)]}}
                status = value if isinstance(value, str) else "submitted"
                if status == "submitted":
                    time_s, fresh, revisions = value
                    record["metrics"].update(time_to_submission=engines.measured(time_s, "s"),
                                             revisions=engines.measured(revisions, "revisions"))
                    record["metrics"]["tokens"].update(fresh=engines.measured(fresh, "tokens"),
                                                       processed=engines.measured(3 * fresh, "tokens"))
                if status == "cut off":
                    continue
                bench.finish(campaign, slot, number, campaign.directory(slot["slot"], number),
                             bench.finish_record(record, status, "", []))
            if status == "submitted":
                for stage in judge.STAGES:
                    code = f"{slot['slot']}-{stage}"
                    key["codes"][code] = {"slot": slot["slot"], "stage": stage}
                    ratings[code] = {"rating": 4, "note": "", **({"accept": True} if stage == "final" else {})}
                    if rate:
                        ratings[code].update(rate(slot, stage) or {})
        path = self.root / "key.json"
        path.write_text(json.dumps(key))
        self.ratings = {"schema_version": 1, "key_sha256": bench.file_hash(path), "ratings": ratings}
        self.campaign, self.key = campaign, path
        self.packet = folder.with_name("packet")
        (self.packet / "images").mkdir(parents=True)
        (self.packet / "index.html").write_text("page")
        for name in "ab":
            (self.packet / f"images/{name}.png").write_text(name)
        self.log_packet()
        self.published = [campaign.heads[0], campaign.head]
        return self.judge()

    def log_packet(self):
        key, files = bench.file_hash(self.key), judge.packet_files(self.packet)
        bench.write_json(self.packet / "packet.json", {"schema_version": 1, "key_sha256": key, "files": files})
        made = bench.file_hash(self.packet / "packet.json")
        self.campaign.append("packet", key_sha256=key, packet_sha256=made, entries=0, files=files)
        self.ratings.update(key_sha256=key, packet_sha256=made)

    def judge(self, campaign=None, ratings=None, published=None, digest=None):
        """`digest` is what the rater published, by default the hash of these ratings."""
        path = self.root / "ratings-to-judge.json"
        made = bench.write_json(path, ratings or self.ratings)
        return judge.judge(campaign or self.campaign, path, digest or made, self.key, self.packet,
                           published or self.published)

    def test_the_ratings_are_the_published_ones(self):
        no = {"accept": False}
        self.assertEqual(self.report(rate=lambda s, stage: no if s["slot"] == "three-symplect3d-1" and stage == "final"
                                     else None)["verdict"], "no_win")
        fixed = bench.file_hash(self.root / "ratings-to-judge.json")
        final = self.ratings["ratings"]["three-symplect3d-1-final"]
        final["accept"] = True
        with self.assertRaisesRegex(judge.Refused, "ratings is not the one that was published"):
            self.judge(digest=fixed)
        final["accept"] = False
        self.assertEqual(self.judge(digest=fixed)["ratings_sha256"], fixed)

    def test_the_commands_ask_for_the_hash_of_the_ratings(self):
        self.report()
        del self.ratings["packet_sha256"]
        made, path = self.campaign.events[-1]["packet_sha256"], self.root / "ratings.json"
        path.write_text(json.dumps(self.ratings))

        def main(*args):
            said = io.StringIO()
            with redirect_stdout(said), redirect_stderr(said):
                return judge.main([str(a) for a in args]), said.getvalue()
        signed = main("check", self.packet, "--packet", made, "--ratings", path)
        digest = bench.file_hash(path)
        self.assertIn(f"ratings sha256 {digest}", signed[1])
        self.assertEqual(main("check", self.packet, "--packet", made, "--ratings", path), signed)
        command = ("judge", self.campaign.folder, "--ratings", path, "--key", self.key, "--packet", self.packet,
                   "--published", *self.published, "--json", self.root / "report.json")
        with self.assertRaises(SystemExit):
            main(*command)
        self.assertEqual(main(*command, "--ratings-sha256", digest), (0, "win\n"))
        self.assertEqual(main(*command, "--ratings-sha256", "0" * 64)[0], 1)

    def test_the_record_that_was_verified_counts(self):
        """Another process changes files after they were verified, and before they are used."""
        self.assertEqual(self.report(ours=[(110, 500, 2)] * 3)["verdict"], "no_win")

        def faster(campaign, real=judge.unfinished):
            for path in campaign.folder.glob("runs/*symplect3d*/*/record.json"):
                record = json.loads(path.read_text())
                record["metrics"]["time_to_submission"]["value"] = 50
                path.write_text(json.dumps(record))
            return real(campaign)
        with mock.patch.object(judge, "unfinished", faster):
            self.assertEqual(self.judge()["verdict"], "no_win")

    def test_the_key_that_was_compared_counts(self):
        ours = lambda slot, stage: {"accept": False} if slot["arm"] == "symplect3d" and stage == "final" else None
        self.assertEqual(self.report(rate=ours)["verdict"], "no_win")

        key = json.loads(self.key.read_text())
        for entry in key["codes"].values():
            arm, other = engines.ARMS if engines.ARMS[0] in entry["slot"] else engines.ARMS[::-1]
            entry["slot"] = entry["slot"].replace(arm, other)

        def swapped(*args, real=judge.check_packet):  # Comes after the hash of the key.
            self.key.write_text(json.dumps(key))
            return real(*args)
        with mock.patch.object(judge, "check_packet", swapped):
            self.assertEqual(self.judge()["verdict"], "no_win")

    def test_a_benchmark_needs_both_warm_ups_and_all_prompts(self):
        for name in (*(bench.speed_scene(arm).name for arm in engines.ARMS), "symplect3d.md", "system.md", "task.md"):
            report = self.report(omit={name})
            self.assertEqual((report["verdict"], report.get("reasons")),
                             ("not_judged", [f"the plan lacks {name}, which both arms need"]))
        tasks = [self.root / f"{name}.json" for name in self.names]
        for path in tasks:
            path.write_bytes(self.files[path.stem])

        def plan(folder):
            said = io.StringIO()
            with redirect_stdout(said), redirect_stderr(said), mock.patch.object(bench, "output_of", lambda *_: ""):
                try:
                    return bench.main(["plan", str(self.root / folder), "--tasks", *map(str, tasks)]), said.getvalue()
                except SystemExit as stop:
                    return stop.code, said.getvalue()
        self.assertEqual(plan("whole")[0], 0)
        bench.speed_scene("symplect3d").unlink()
        code, said = plan("half")
        self.assertEqual(code, 2)
        self.assertIn("speed_scene", said)

    def test_every_start_of_an_engine_was_warmed_up(self):
        for value in ("submitted", "gave_up"):
            ok = {"sha256": "symplect3d", "warm_up": "ok"}
            for change in ({"starts": []}, {"starts": [ok, {**ok, "warm_up": "none"}]},
                           {"starts": [{**ok, "warm_up": "timeout"}]}, {"mode": "process"}, {"sandboxed": False},
                           {"sha256": "other"}, {"starts": [ok, {**ok, "sha256": "other"}]}):
                real = bench.finish_record

                def finish_record(record, *more):
                    if record["slot"] == "two-symplect3d-3":
                        record["environment"]["engine"].update(change)
                    return real(record, *more)
                ours = [(50, 500, 2), (50, 500, 2), (50, 500, 2) if value == "submitted" else value]
                with self.subTest(value=value, **change), mock.patch.object(bench, "finish_record", finish_record), \
                        self.assertRaisesRegex(bench.LedgerError, "two-symplect3d-3: the (engine|record names other)"):
                    self.report(ours=ours)

    def test_no_judgement_before_the_last_attempt_is_recovered(self):
        cut = {("one", "blender"): [["api_error", "api_error", "cut off"], *[(100, 1000, 5)] * 2]}
        report = self.report(by_task=cut)
        self.assertEqual(report["verdict"], "not_judged")
        self.assertIn("one-blender-1: running", report["reasons"][0])
        picture = np.zeros((2, 2, 3), np.uint8)
        with mock.patch.object(judge, "stage_pictures", lambda *_: {s: [picture] for s in judge.STAGES}), \
                self.assertRaisesRegex(judge.Refused, "one-blender-1: running"):
            judge.make_packet(self.campaign, self.root / "packet")

    def test_the_plan_holds_every_public_task_and_run(self):
        late = self.data / "tasks/four.json"
        late.write_bytes(self.files["one"].replace(b'"one"', b'"four"'))
        report = self.report()
        self.assertEqual((report["verdict"], report["reasons"]),
                         ("not_judged", ["the public task four is missing or changed"]))
        late.unlink()  # A task that is gone later was still left out.
        with self.assertRaisesRegex(bench.LedgerError, "public_tasks.json changed"):
            self.judge()
        slots = bench.slots_for(self.names, list(engines.ARMS), 3)
        report = self.report(slots=[s for s in slots if s["slot"] != "one-blender-3"])
        self.assertEqual(report["verdict"], "not_judged")
        self.assertIn("does not hold every task", report["reasons"][0])

    def test_published_heads(self):
        self.report()

        def verdict(*heads):
            report = self.judge(published=list(heads))
            return report["verdict"], report.get("reasons")
        first, last = self.published
        self.assertEqual(verdict(first, last)[0], "win")
        self.assertEqual(verdict(last), ("not_judged", ["the ledger head of the plan was not published"]))
        self.assertEqual(verdict(first, self.campaign.heads[-2]),
                         ("not_judged", ["the last ledger head was not published, so lines may have been added since"]))
        with self.assertRaisesRegex(judge.Refused, "rewritten"):
            verdict(first, last, "0" * 64)
        self.campaign.append("repaired", removed_bytes=1, removed_sha256="0")
        self.assertEqual(verdict(first, last)[0], "not_judged", "a line after the published end")
        self.assertEqual(verdict(first, last, self.campaign.head)[0], "win")

    def test_a_second_result_cannot_turn_the_verdict(self):
        """The plan and the packet are published, and someone then adds a better end to a slow run."""
        slow = [(110, 500, 2)] * 3
        self.assertEqual(self.report(ours=slow)["verdict"], "no_win")
        folder, head = self.campaign.folder, self.campaign.head
        with (folder / "ledger.jsonl").open("ab") as ledger:
            for event in [e for e in self.campaign.events if e["event"] == "finished" and "symplect3d" in e["slot"]]:
                path = self.campaign.directory(event["slot"], event["attempt"]) / "record.json"
                record = json.loads(path.read_text())
                record["metrics"]["time_to_submission"]["value"] = 50
                path.write_text(json.dumps(record))
                line = json.dumps({**event, "record_sha256": bench.file_hash(path), "previous": head}).encode()
                ledger.write(line + b"\n")
                head = bench.sha256(line)
        with self.assertRaisesRegex(bench.LedgerError, "cannot be finished, the run is done"):
            self.judge(campaign=bench.Campaign(folder))

    def test_results_need_the_fixed_programs_and_model(self):
        for change in (lambda r: r["programs"].update(engine={"executable_sha256": "other"}),
                       lambda r: r["programs"].update(agent={"executable_sha256": "other"}),
                       lambda r: r["agent"].update(account="signed_in_account"),
                       lambda r: r["agent"]["models"].append("claude-small")):
            real = bench.finish_record

            def finish_record(record, *more):
                if record["slot"] == "one-blender-2":
                    change(record)
                return real(record, *more)
            with mock.patch.object(bench, "finish_record", finish_record), \
                    self.assertRaisesRegex(bench.LedgerError, "one-blender-2: the record names (other|another login)"):
                self.report()

    def test_an_exchanged_picture_or_page_is_found(self):
        def swap(folder):
            a, b = (folder / f"images/{name}.png" for name in "ab")
            kept = a.read_bytes()
            a.write_bytes(b.read_bytes()), b.write_bytes(kept)

        def relist(folder):  # Also the list of the packet follows the exchange.
            swap(folder)
            listed = json.loads((folder / "packet.json").read_text())
            bench.write_json(folder / "packet.json", {**listed, "files": judge.packet_files(folder)})
        for name, change in {"pictures": swap, "pictures and list": relist,
                             "page": lambda f: (f / "index.html").write_text("other"),
                             "new": lambda f: (f / "images/c.png").write_text("c"),
                             "missing": lambda f: (f / "images/a.png").unlink()}.items():
            with self.subTest(name):
                self.assertEqual(self.report()["verdict"], "win")
                change(self.packet)
                with self.assertRaises(judge.Refused):
                    self.judge()
                with self.assertRaises(judge.Refused):
                    judge.check_packet(self.packet, self.ratings["packet_sha256"])

    def test_the_rater_signs_the_packet(self):
        self.report()
        made = self.ratings.pop("packet_sha256")
        with self.assertRaisesRegex(judge.Refused, "did not confirm"):
            self.judge()
        path = self.root / "ratings.json"
        path.write_text(json.dumps(self.ratings))

        def check(digest):
            with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                return judge.main(["check", str(self.packet), "--packet", digest, "--ratings", str(path)])
        self.assertEqual(check("0" * 64), 1)
        self.assertNotIn("packet_sha256", json.loads(path.read_text()))
        self.assertEqual(check(made), 0)
        self.assertEqual(self.judge(ratings=json.loads(path.read_text()))["verdict"], "win")

    def test_a_packet_cannot_leave_out_a_submission(self):
        self.report()
        key = json.loads(self.key.read_text())
        for code in [c for c, e in key["codes"].items() if e["slot"] == "one-blender-1"]:
            del key["codes"][code], self.ratings["ratings"][code]
        self.key.write_text(json.dumps(key))
        self.ratings["key_sha256"] = bench.file_hash(self.key)
        with self.assertRaisesRegex(judge.Refused, "no packet with this key"):
            self.judge()
        self.log_packet()
        with self.assertRaisesRegex(judge.Refused, "every stage of every submission"):
            self.judge(published=[*self.published, self.campaign.head])

    def test_no_packet_of_an_unfinished_benchmark(self):
        self.report(until="one-symplect3d-2")
        with self.assertRaisesRegex(judge.Refused, "one-symplect3d-2: open"):
            judge.make_packet(self.campaign, self.root / "packet")

    def test_rules_cannot_change_before_the_judgement(self):
        self.report()
        (self.data / "rules.json").write_bytes(self.rules + b" ")
        for action in (lambda: judge.make_packet(self.campaign, self.root / "packet"),
                       self.judge):
            with self.assertRaisesRegex(bench.LedgerError, "rules.json changed"):
                action()
        self.assertIn("model_judge.py", bench.campaign_files({}, []))

    def test_win_and_the_reasons_against_it(self):
        report = self.report()
        self.assertEqual(report["verdict"], "win")
        self.assertEqual(report["as_recorded"]["tasks_won"], self.names)
        json.dumps(judge.finite(report), allow_nan=False)
        slow, costly, fussy = (95, 500, 2), (50, 950, 2), (50, 500, 5)
        for name, value in {"time": slow, "tokens": costly, "revisions": fussy, "equal": (100, 1000, 5)}.items():
            with self.subTest(name):
                self.assertEqual(self.report(ours=[value] * 3)["verdict"], "no_win")
        # Equal runs are not won: 6 of 9 pairs, although the median leads.
        self.assertEqual(self.report(ours=[(50, 500, 2)] * 2 + [(100, 1000, 5)])["verdict"], "no_win")
        # One of the metrics is not enough, and the processed tokens count as well.
        tokens = self.report(ours=[(1, 950, 1)] * 3)["as_recorded"]["by_task"]["one"]["metrics"]
        self.assertEqual({k: v["beats"] for k, v in tokens.items()},
                         {"time": True, "fresh_tokens": False, "processed_tokens": False, "revisions": True})

    def test_failures_count_against_the_arm(self):
        good = (50, 500, 2)
        for status in ("time_limit", "token_limit", "revision_limit", "gave_up"):
            self.assertEqual(self.report(ours=[status, status, good])["verdict"], "no_win", status)
        # One failure leaves 6 of 9 pairs, which is below the 7 that the rules ask for.
        self.assertEqual(self.report(ours=[good, good, "time_limit"])["verdict"], "no_win")
        self.assertEqual(self.report(theirs=["time_limit"] * 3)["verdict"], "win")
        self.assertEqual(self.report(ours=["gave_up"] * 3, theirs=["gave_up"] * 3)["verdict"], "no_win")

    def test_most_tasks_and_a_hidden_one(self):
        lost = [(100, 1000, 5)] * 3
        self.assertEqual(self.report(by_task={("one", "symplect3d"): lost})["verdict"], "win")
        self.assertEqual(self.report(by_task={("three", "symplect3d"): lost})["verdict"], "no_win")
        self.assertEqual(self.report(by_task={(n, "symplect3d"): lost for n in ("one", "two")})["verdict"], "no_win")

    def test_ratings(self):
        def ours(rating, *stages):
            return lambda slot, stage: {"rating": rating} if slot["arm"] == "symplect3d" and stage in stages else None
        self.assertEqual(self.report(rate=ours(5, "final"))["verdict"], "win")
        for stage in judge.STAGES:
            self.assertEqual(self.report(rate=ours(3, stage))["verdict"], "no_win", stage)
        rejected = self.report(rate=lambda s, stage: {"accept": False} if s["arm"] == "symplect3d" and stage == "final" else None)
        self.assertEqual(rejected["verdict"], "no_win")

    def test_the_mean_is_over_every_single_rating(self):
        """One bad run of three does not move a median, but it does move the mean."""
        def rate(slot, stage):
            bad = slot["arm"] == "symplect3d" and stage == "clay" and slot["repeat"] == 1
            return {"rating": 1} if bad else None
        report = self.report(rate=rate)["as_recorded"]
        self.assertEqual(report["by_task"]["one"]["ratings"]["symplect3d"]["clay"], 4)
        self.assertEqual((report["mean_ratings"]["symplect3d"]["clay"], report["mean_ratings"]["blender"]["clay"]), (3, 4))
        self.assertEqual((report["stages_rated_lower"], report["win"]), (["clay"], False))

    def test_retries_cannot_rescue_a_result(self):
        slots = {f"{n}-symplect3d-1" for n in self.names}
        report = self.report(retried=slots)
        self.assertEqual((report["as_recorded"]["win"], report["repeats_count_against_symplect3d"]["win"]), (True, False))
        self.assertEqual(report["verdict"], "no_win")
        # Who drops a good run of the baseline and keeps a worse one gains nothing either.
        report = self.report(retried={f"{n}-blender-1" for n in self.names})
        self.assertEqual((report["as_recorded"]["win"], report["verdict"]), (True, "no_win"))
        # Even one costs: its full rating raises the mean of the baseline above an equal one.
        one = {"one-blender-1"}
        report = self.report(retried=one)
        self.assertEqual((report["as_recorded"]["win"], report["verdict"]), (True, "no_win"))
        rate = lambda slot, stage: {"rating": 3} if slot["arm"] == "blender" else None
        self.assertEqual(self.report(retried=one, rate=rate)["verdict"], "win")

    def test_a_baseline_without_a_result_is_no_failure(self):
        out = ["api_error"] * 3
        for arm, count in (("theirs", 2), ("theirs", 3), ("ours", 3)):
            good = [(50, 500, 2)] if arm == "ours" else [(100, 1000, 5)]
            report = self.report(**{arm: [out] * count + good * (3 - count)})
            self.assertEqual(report["as_recorded"]["tasks_won"], [], (arm, count))
            self.assertEqual(report["verdict"], "no_win")

    def test_not_judged(self):
        self.assertIn("open", self.report(until="one-symplect3d-2")["reasons"][0])
        self.assertEqual(self.report(purpose="practice")["verdict"], "not_judged")
        (self.data / "hidden.json").write_text('{"schema_version": 1, "sealed": []}')
        report = self.report()
        self.assertEqual(report["verdict"], "not_judged")
        self.assertIn("no task matches a published commitment to a hidden task", report["reasons"])

    def test_no_hidden_task_can_be_left_out(self):
        sealed = json.loads((self.data / "hidden.json").read_text())
        sealed["sealed"].append({"label": "the other one", "sha256": "1" * 64})
        (self.data / "hidden.json").write_text(json.dumps(sealed))
        report = self.report()
        self.assertEqual((report["verdict"], report["reasons"]),
                         ("not_judged", ["the committed hidden task the other one is missing"]))

    def test_ratings_must_fit_the_packet(self):
        self.report()
        code = "one-blender-1-final"
        for change in (lambda r: r.update(key_sha256="0"), lambda r: r["ratings"].pop(code),
                       lambda r: r["ratings"][code].update(rating=6), lambda r: r["ratings"][code].pop("accept"),
                       lambda r: r["ratings"].update(new=r["ratings"][code])):
            ratings = copy.deepcopy(self.ratings)
            change(ratings)
            with self.assertRaises(judge.Refused):
                self.judge(ratings=ratings)

    def test_the_key_cannot_be_exchanged(self):
        self.report()
        key = json.loads(self.key.read_text())
        ours, theirs = (key["codes"][f"one-{arm}-1-final"] for arm in engines.ARMS)
        ours["slot"], theirs["slot"] = theirs["slot"], ours["slot"]
        self.key.write_text(json.dumps(key))
        with self.assertRaisesRegex(judge.Refused, "the key is not the one"):
            self.judge()

    def rated(self, **results):
        """From the records to the verdict with a real packet and the real commands."""
        self.report(**results)
        folder, ratings = self.campaign.folder.with_name("real"), self.root / "real-ratings.json"
        picture = np.zeros((2, 2, 3), np.uint8)
        with mock.patch.object(judge, "stage_pictures", lambda *_: {s: [picture] for s in judge.STAGES}):
            made = judge.make_packet(self.campaign, folder)
        key = Path(f"{folder}-key.json")
        codes = json.loads(key.read_text())["codes"]
        ratings.write_text(json.dumps({"schema_version": 1, "key_sha256": bench.file_hash(key), "ratings": {
            code: {"rating": 4, "accept": True} for code in codes}}))
        digest = judge.sign_ratings(judge.check_packet(folder, made), made, ratings)
        heads = [self.campaign.heads[0], self.campaign.head]
        report = judge.judge(self.campaign, ratings, digest, key, folder, heads)
        json.dumps(judge.finite(report), allow_nan=False)
        return len(codes), report["verdict"]

    def test_runs_without_a_submission_are_judged(self):
        none, out = ["time_limit", "gave_up", "token_limit"], [["api_error"] * 3] * 3
        both = {(name, arm): none for name in ("one", "two") for arm in engines.ARMS}
        for name, results, expected in (
                ("nobody", {"ours": none, "theirs": none}, (0, "no_win")),
                ("nobody, no service", {"ours": out, "theirs": out}, (0, "no_win")),
                ("only the baseline", {"ours": none}, (36, "no_win")),
                ("only symplect3d", {"theirs": none}, (36, "win")),
                ("one task", {"by_task": {k: v for k, v in both.items() if k[0] == "one"}}, (48, "win")),
                ("two tasks", {"by_task": both}, (24, "no_win"))):
            with self.subTest(name):
                self.assertEqual(self.rated(**results), expected)

    def test_an_empty_packet_needs_every_run(self):
        none = ["gave_up"] * 3
        for purpose in ("benchmark", "practice"):
            self.report(ours=none, theirs=none, until="three-blender-3", purpose=purpose)
            with self.subTest(purpose), self.assertRaisesRegex(judge.Refused, "open|no submission to rate yet"):
                judge.make_packet(self.campaign, self.root / "packet")

    def test_order_of_the_packet(self):
        self.report()
        picture = np.zeros((2, 2, 3), np.uint8)
        with mock.patch.object(judge, "stage_pictures", lambda *_: {s: [picture] for s in judge.STAGES}), \
                mock.patch.object(judge.random.SystemRandom, "shuffle", lambda self, x: x.reverse()):
            judge.make_packet(self.campaign, self.root / "packet")
        codes = json.loads((self.root / "packet-key.json").read_text())["codes"]
        html = (self.root / "packet/index.html").read_text()
        for stage in judge.STAGES:
            places = [html.index(f"images/{c}-0.png") for c, e in codes.items() if e["stage"] == stage]
            self.assertEqual(places, sorted(places, reverse=True), "the page keeps the order of the plan")

    def test_seal_shows_only_a_hash(self):
        path = self.root / "secret.json"
        path.write_bytes(self.files["three"])
        made = judge.seal(path)
        self.assertEqual(set(made), {"label", "sha256"})
        self.assertIn(made["sha256"], bench.sealed_tasks((self.data / "hidden.json").read_bytes()))
        with redirect_stdout(io.StringIO()):
            self.assertEqual(judge.main(["verify", str(path)]), 0)
            path.write_bytes(self.files["three"] + b" ")
            self.assertEqual(judge.main(["verify", str(path)]), 1)
        task = json.loads(self.files["three"])
        del task["nonce"]
        path.write_text(json.dumps(task))
        with self.assertRaisesRegex(judge.Refused, "nonce"):
            judge.seal(path)


if __name__ == "__main__":
    unittest.main()
