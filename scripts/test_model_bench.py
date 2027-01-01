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
import stat
import sys
import tempfile
import threading
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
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
    "inputTokens": 10, "cacheCreationInputTokens": 200, "cacheReadInputTokens": 3000, "outputTokens": 40}}}})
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
        self.assertEqual(geometry.Mesh(corners + 4e-7 * noise, faces).open_edges(), 0)
        self.assertGreater(geometry.Mesh(corners + 2e-5 * noise, faces).open_edges(), 0)
        self.assertGreater(geometry.Mesh(corners + 4e-7 * noise, faces[1:]).open_edges(), 0)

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
        engine = engines.Engine("symplect3d", "process", Path(folder) / "own", self.root, self.fake, False)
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

        def other_mask(out):
            (out / "images/front_mask.png").write_bytes((out / "images/top_mask.png").read_bytes())
        self.assertEqual(self.failed(), [])
        self.assertEqual(self.failed(manifest(lambda d: d["images"].pop())), ["image hero final"])
        self.assertEqual(self.failed(flat), ["image hero final"])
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
        made = engines.Engine("symplect3d", mode, self.root / f"own-{mode}", self.root, binary or self.fake, False)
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
        engine = engines.Engine("blender", "resident", self.root / "own", self.root, self.fake, False)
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
        self.assertEqual((session.harness(), session.final_render, session.engine_s), (3200, 1000, 20))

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
            return bench.finish_record(record, result, "fake", terms)
        command = functools.partial(bench.command_run, attempt=attempt)
        with mock.patch.object(bench, "command_run", command), \
                mock.patch.object(bench, "agent_fault", lambda program: self.fault):
            self.code = self.main("run", self.folder, "--blender", self.fake, *more)
        return seen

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
        again = self.run_fake(["submitted", "submitted"])
        self.assertEqual(again[0], ("block-blender-1", 2, "interrupted: the harness was cut off"))
        record = json.loads((self.folder / "runs/block-blender-1/1/record.json").read_text())
        self.assertEqual(record["status"], "interrupted")
        self.assertEqual(self.states(), ["done", "done"])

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
            agent = program(self.root / "agent", AGENT, steps=[], model="m", fail="", signed_in=signed_in)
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
        problems, hidden = bench.plan_problems({"block": "0" * 64}, {"min_hidden_tasks": 1})
        self.assertEqual((len(problems), hidden), (6 + len(bench.sealed_tasks()), set()))

    def test_order_alternates(self):
        first = [s["arm"] for s in bench.slots_for(["a", "b"], ["x", "y"], 2)][::2]
        self.assertEqual(first, ["x", "y", "y", "x"])


class WholeRunTest(CampaignCase):
    def go(self, steps, model=None, fail="", **limits):
        task = block_task()
        task["limits"].update(limits)
        self.plan(repeats=1, task=task)
        rules = geometry.load_json(bench.DATA / "rules.json")
        agent = program(self.root / "agent", AGENT, steps=steps, model=model or rules["model"], fail=fail,
                        signed_in=True)
        with mock.patch.object(engines, "Engine", functools.partial(engines.Engine, sandboxed=False)):
            self.assertEqual(self.main("run", self.folder, "--blender", self.fake, "--agent", agent), 0, self.said.getvalue())
        self.out = self.folder / "runs/block-blender-1/1"
        return json.loads((self.out / "record.json").read_text())

    def test_from_plan_to_packet(self):
        record = self.go([(json.dumps(WIDE), "preview"), (json.dumps(GOOD), "submit")])
        self.assertEqual(record["status"], "submitted", record["detail"])
        metrics = record["metrics"]
        self.assertEqual(metrics["revisions"]["value"], 2)
        self.assertEqual(metrics["tokens"]["fresh"]["value"], 250)
        self.assertEqual(metrics["tokens"]["cache_read"]["value"], 3000)
        for name in ("time_to_submission", "active_time", "engine_time", "final_render", "engine_peak_memory"):
            self.assertGreater(metrics[name]["value"], 0, name)
        self.assertEqual(metrics["previews"]["first"]["runs"], 1)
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
        digest = judge.make_packet(bench.Campaign(self.folder), packet)
        html = (packet / "index.html").read_text()
        for word in ("symplect3d", "blender", "fake", "campaign", getpass.getuser() + "/"):
            self.assertNotIn(word, html.lower())
        self.assertIn(digest, html)
        self.assertEqual(sorted(p.name for p in packet.iterdir()), ["images", "index.html"])
        pictures = list((packet / "images").iterdir())
        self.assertEqual(len(pictures), 3 + 3 + 1 + 1)
        for path in pictures:
            data = path.read_bytes()
            for chunk in (b"tEXt", b"iTXt", b"zTXt", b"tIME", b"eXIf"):
                self.assertNotIn(chunk, data)
        key = json.loads((self.root / "packet-key.json").read_text())
        self.assertEqual(len(key["codes"]), 4)
        self.assertEqual(bench.Campaign(self.folder).events[-1]["key_sha256"], digest)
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
            with mock.patch.object(bench, "plain_png", lambda path: b"other"):
                self.assertEqual(self.main(*replay), 1)

    def test_ends_without_a_submission(self):
        cases = {
            "gave_up": ([(json.dumps(WIDE), "submit")], {}), "api_error": ([], {"fail": "overloaded"}),
            "agent_error": ([], {"fail": "Prompt is too long"}),
            "overran": ([(json.dumps(GOOD), "submit")], {"fail": "HANG"}),
            "wrong_model": ([(json.dumps(GOOD), "submit")], {"model": "other"}),
            "token_limit": ([(json.dumps(GOOD), "submit")], {"fresh_tokens": 249}),
            "time_limit": ([("SLEEP", "check")], {"active_s": 1})}
        for status, (steps, more) in cases.items():
            # The picture of the reference takes seconds and is tested in the run above.
            small = mock.patch.object(bench, "reference_sheet", lambda *a: np.zeros((8, 8, 3), np.uint8))
            with self.subTest(status), small, mock.patch.object(bench, "LAST_WORDS_S", 1):
                record = self.go(steps, **more)
                self.assertEqual(record["status"], status, record["detail"])
                self.folder.rename(self.root / f"done-{status}")

    def test_the_agent_sees_nothing_personal(self):
        rules = geometry.load_json(bench.DATA / "rules.json")
        command = bench.agent_command("agent", rules, self.root / "s")
        value = dict(zip(command, command[1:]))
        self.assertEqual((value["--model"], value["--effort"]), (rules["model"], rules["effort"]))
        self.assertEqual((value["--tools"], value["--setting-sources"]), ("Read,Write,Edit", ""))
        for flag in ("--restricted", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence"):
            self.assertIn(flag, command)
        self.assertNotEqual(value["--system-prompt"], dict(zip(c := bench.agent_command("agent", rules, "s"), c[1:]))["--system-prompt"])
        with mock.patch.dict(os.environ, {"SECRET_THING": "x", "ANTHROPIC_API_KEY": "k"}):
            env, account = bench.agent_environment(self.root)
        self.assertEqual((account, "SECRET_THING" in env), ("token", False))
        self.assertEqual(list(Path(env["CLAUDE_CONFIG_DIR"]).iterdir()), [])
        for name in ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "CLAUDE_CODE_DISABLE_AUTO_MEMORY"):
            self.assertEqual(env[name], "1")

    def test_both_arms_read_the_same_task(self):
        task = geometry.load_task(PRACTICE)
        objects = geometry.reference(task)
        results = geometry.check_geometry(task, objects, geometry.silhouettes(task, objects))
        text = bench.task_prompt(task, results, "ENGINE TEXT")
        for word in ("blender", "symplect3d", "{"):
            self.assertNotIn(word, text.lower())
        self.assertIn("base width: 0.398 to 0.402", text)


class SpeedTest(Folder):
    def test_both_modes_and_program_size(self):
        scene = '[["slab_@EDIT@", [0, 0, 0], [1, 1, 1]]]'
        request = engines.request_for(block_task(), [("hero", "draft")], "preview", [64, 48], 1, meshes=False)
        for mode in engines.MODES:
            def made(mode):
                own = Path(tempfile.mkdtemp(dir=self.root))
                return engines.Engine("symplect3d", mode, own, self.root, self.fake, False)
            row = bench.speed_rows(made, mode, "draft", scene, request, 3, 60)
            self.assertEqual((row["first"]["runs"], row["later"]["runs"], row["failed"]), (1, 2, 0))
            self.assertGreater(row["peak_memory"]["value"], 1_000_000)
            broken = bench.speed_rows(made, mode, "draft", "nonsense @EDIT@", request, 2, 60)
            self.assertEqual((broken["failed"], broken["first"]["median"]["status"]), (2, "not_measured"))
        size = engines.install_size("symplect3d", self.fake)
        self.assertEqual(size["executable"]["value"], self.fake.stat().st_size)

    def test_an_arm_without_the_contract_is_not_measured(self):
        old = program(self.root / "old", "#!{python}\nimport sys\nsys.exit(2)\n")
        with mock.patch.object(bench, "builtin_rows", lambda *a: bench.speed_rows(
                lambda m: engines.Engine("symplect3d", m, self.root / "x", self.root, self.fake, False),
                "process", "built-in", '[["a", [0, 0, 0], [1, 1, 1]]]',
                engines.request_for(block_task(), [], "preview", [64, 48], 1), 1, 60)), redirect_stdout(io.StringIO()):
            self.assertEqual(bench.main(["speed", "symplect3d", "--symplect3d", str(old), "--json", str(self.root / "s.json")]), 0)
        report = json.loads((self.root / "s.json").read_text())
        self.assertEqual([r["first"]["median"]["status"] for r in report["rows"]], ["not_measured"] * 4 + ["measured"])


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

    def report(self, ours=None, theirs=None, by_task=None, rate=None, retried=(), skip=(), purpose="benchmark"):
        """`ours` and `theirs` are (time, fresh, revisions) or a status, for each repeat."""
        folder = Path(tempfile.mkdtemp(dir=self.root)) / "campaign"
        slots = bench.slots_for(self.names, list(engines.ARMS), 3)
        campaign = bench.Campaign.create(
            folder, {"campaign": "c", "purpose": purpose, "commit": "x", "slots": slots},
            {"rules.json": self.rules, **{f"tasks/{n}.json": d for n, d in self.files.items()}})
        key, ratings = {"schema_version": 1, "campaign": "c", "codes": {}}, {}
        plain = {"symplect3d": ours or [(50, 500, 2)] * 3, "blender": theirs or [(100, 1000, 5)] * 3}
        for slot in slots:
            if slot["slot"] in skip:
                continue
            result = (by_task or {}).get((slot["task"], slot["arm"]), plain[slot["arm"]])[slot["repeat"] - 1]
            rows = ["api_error"] * (slot["slot"] in retried) + (result if isinstance(result, list) else [result])
            for number, value in enumerate(rows, 1):
                record = bench.base_record(campaign, slot, number, None)
                record["metrics"] = bench.empty_metrics("made up")
                status = value if isinstance(value, str) else "submitted"
                if status == "submitted":
                    time_s, fresh, revisions = value
                    record["metrics"].update(time_to_submission=engines.measured(time_s, "s"),
                                             revisions=engines.measured(revisions, "revisions"))
                    record["metrics"]["tokens"].update(fresh=engines.measured(fresh, "tokens"),
                                                       processed=engines.measured(3 * fresh, "tokens"))
                campaign.append("started", slot=slot["slot"], attempt=number, retry_reason=None)
                campaign.directory(slot["slot"], number).mkdir(parents=True)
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
        campaign.append("packet", key_sha256=bench.file_hash(path), entries=len(ratings))
        self.published = [campaign.heads[0], campaign.head]
        return judge.judge(campaign, self.ratings, path, self.published)

    def test_published_heads(self):
        self.report()

        def verdict(*heads):
            report = judge.judge(self.campaign, self.ratings, self.key, list(heads))
            return report["verdict"], report.get("reasons")
        first, last = self.published
        self.assertEqual(verdict(first, last)[0], "win")
        self.assertEqual(verdict(last), ("not_judged", ["the ledger head of the plan was not published"]))
        self.assertEqual(verdict(first, self.campaign.heads[-2]),
                         ("not_judged", ["no ledger head was published after the packet was made"]))
        with self.assertRaisesRegex(judge.Refused, "rewritten"):
            verdict(first, last, "0" * 64)

    def test_a_packet_cannot_leave_out_a_submission(self):
        self.report()
        key = json.loads(self.key.read_text())
        for code in [c for c, e in key["codes"].items() if e["slot"] == "one-blender-1"]:
            del key["codes"][code], self.ratings["ratings"][code]
        self.key.write_text(json.dumps(key))
        self.ratings["key_sha256"] = bench.file_hash(self.key)
        with self.assertRaisesRegex(judge.Refused, "no packet with this key"):
            judge.judge(self.campaign, self.ratings, self.key, self.published)
        self.campaign.append("packet", key_sha256=self.ratings["key_sha256"], entries=0)
        with self.assertRaisesRegex(judge.Refused, "every stage of every submission"):
            judge.judge(self.campaign, self.ratings, self.key, [*self.published, self.campaign.head])

    def test_no_packet_of_an_unfinished_benchmark(self):
        self.report(skip={"one-symplect3d-2"})
        with self.assertRaisesRegex(judge.Refused, "one-symplect3d-2: open"):
            judge.make_packet(self.campaign, self.root / "packet")

    def test_rules_cannot_change_before_the_judgement(self):
        self.report()
        (self.data / "rules.json").write_bytes(self.rules + b" ")
        for action in (lambda: judge.make_packet(self.campaign, self.root / "packet"),
                       lambda: judge.judge(self.campaign, self.ratings, self.key, self.published)):
            with self.assertRaisesRegex(bench.LedgerError, "rules.json changed"):
                action()
        self.assertIn("model_judge.py", bench.campaign_files([], []))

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

    def test_retries_cannot_rescue_a_result(self):
        slots = {f"{n}-symplect3d-1" for n in self.names}
        report = self.report(retried=slots)
        self.assertEqual((report["as_recorded"]["win"], report["repeats_count_against_symplect3d"]["win"]), (True, False))
        self.assertEqual(report["verdict"], "no_win")
        # Who drops a good run of the baseline and keeps a worse one gains nothing either.
        report = self.report(retried={f"{n}-blender-1" for n in self.names})
        self.assertEqual((report["as_recorded"]["win"], report["verdict"]), (True, "no_win"))
        self.assertEqual(self.report(retried={"one-blender-1"})["verdict"], "win")

    def test_a_baseline_without_a_result_is_no_failure(self):
        out = ["api_error"] * 3
        for arm, count in (("theirs", 2), ("theirs", 3), ("ours", 3)):
            good = [(50, 500, 2)] if arm == "ours" else [(100, 1000, 5)]
            report = self.report(**{arm: [out] * count + good * (3 - count)})
            self.assertEqual(report["as_recorded"]["tasks_won"], [], (arm, count))
            self.assertEqual(report["verdict"], "no_win")

    def test_not_judged(self):
        self.assertIn("open", self.report(skip={"one-symplect3d-2"})["reasons"][0])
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
                judge.judge(self.campaign, ratings, self.key, self.published)

    def test_the_key_cannot_be_exchanged(self):
        self.report()
        key = json.loads(self.key.read_text())
        ours, theirs = (key["codes"][f"one-{arm}-1-final"] for arm in engines.ARMS)
        ours["slot"], theirs["slot"] = theirs["slot"], ours["slot"]
        self.key.write_text(json.dumps(key))
        with self.assertRaisesRegex(judge.Refused, "the key is not the one"):
            judge.judge(self.campaign, self.ratings, self.key, self.published)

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
        self.assertIn(made["sha256"], bench.sealed_tasks())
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
