"""Run the release check against small fake builds. Nothing is rendered."""
import getpass
import hashlib
import importlib.util
import json
import os
import re
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).with_name("release_check.py")
VERSION = next(line.split('"')[1] for line in
               (SCRIPT.parent.parent / "Cargo.toml").read_text().splitlines()
               if line.startswith("version = "))
# Behaves like the CLI as far as the checks look. FAULT selects one thing to get wrong.
FAKE = """#!{python}
import os, sys
from pathlib import Path
FAULT, VERSION = {fault!r}, {version!r}
command, rest = (sys.argv[1], sys.argv[2:]) if len(sys.argv) > 1 else ("help", [])
args = dict(zip(rest[::2], rest[1::2]))

def stop(code, message="bad input"):
    print("symplect3d: " + message, file=sys.stderr)
    sys.exit(code)

if command in ("--help", "-h", "help") or "--help" in rest or "-h" in rest:
    print("USAGE\\nEXIT CODES:")
elif command in ("--version", "-V"):
    print("symplect3d " + VERSION)
elif command == "list-scenes":
    print("sunset_pole_clouds\\nsnow_shore_macro")
elif command == "render":
    scene = args.get("--scene", "sunset_pole_clouds")
    valid = scene != "bad" and args.get("--width") != "0" and len(rest) % 2 == 0
    valid = valid and args.get("--pass") != "bad" and "--unknown" not in args
    valid = valid and args.get("--frame") != "900"
    if not valid:
        stop(0 if FAULT == "accepts_invalid" else 2)
    if FAULT == "slow":
        sum(range(5_000_000))
    frame, frames = int(args.get("--frame", 0)), int(args.get("--frames", 1))
    out = Path(args.get("--out", "out"))
    try:
        out.mkdir(parents=True, exist_ok=True)
        for number in range(frame, frame + frames):
            clay = 240 <= number < 390 or 630 <= number < 750
            if FAULT == "late_cut":
                clay = 241 <= number < 390 or 630 <= number < 750
            names = ["beauty", "clay"]
            if args.get("--pass") == "timeline":
                names = ["timeline"]
            for name in names:
                shown = ("clay" if clay else "beauty") if name == "timeline" else name
                text = scene + shown + str(number)
                if FAULT == "threads" and shown == "beauty":
                    text += os.environ.get("RAYON_NUM_THREADS", "")
                if FAULT == "new_pixels" and shown == "beauty":
                    text += "new"
                (out / f"{{name}}_{{number:04d}}.png").write_text(text)
            if "--qa-json" in args:
                report = Path(args["--qa-json"])
                if frames > 1:
                    report = report.with_name(f"qa_{{number:04d}}.json")
                report.write_text('{{"pass": true, "geometry_parity_mismatch_px": %d, '
                                  '"clay_max_chroma_diff": 0, "clay_non_neutral_px": 0, '
                                  '"geometry_hash": "00"}}' % (FAULT == "parity"))
    except OSError as error:
        if FAULT != "claims_success":
            stop(1, str(error))
    print("Rendered scene in 12.5 ms | pass=true")
elif command == "audio":
    if args.get("--duration") in ("0", "NaN"):
        stop(2)
    out = Path(args["--out"])
    text = args.get("--scene", "") + args["--duration"]
    if FAULT == "audio":
        text += str(os.getpid())
    try:
        out.write_text(text)
    except OSError as error:
        # An error that names private places, to check that the record hides them.
        stop(1, f"{{error}} {home} /home/somebody/x {user} {host}")
    if FAULT == "audio_error":
        stop(1, f"{{Path(__file__).resolve()}} {home}/secret /home/somebody/x {user} {host}")
    print("Synthesized")
else:
    stop(2)
"""
CARGO = """#!{python}
print("symplect3d v0.0.0 (/somewhere)\\nrayon v1.12.0\\n{extra}")
"""


@unittest.skipIf(os.name == "nt", "the fake builds are scripts with a shebang line")
class ReleaseCheckTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        (self.dir / "tools").mkdir()
        self.cargo("")

    def script(self, path, text):
        path.write_text(text)
        path.chmod(path.stat().st_mode | stat.S_IXUSR)
        return path

    def cargo(self, extra):
        self.script(self.dir / "tools" / "cargo",
                    CARGO.format(python=sys.executable, extra=extra))

    def fake(self, name="build", fault=""):
        text = FAKE.format(python=sys.executable, fault=fault, version=VERSION,
                           home=Path.home(), user=getpass.getuser(), host=socket.gethostname())
        return self.script(self.dir / name, text)

    def check(self, *args, binary=None, fault="", path=None):
        out = self.dir / "record"
        command = [sys.executable, SCRIPT, "--binary", binary or self.fake(fault=fault),
                   "--out", out, *args]
        path = path or f"{self.dir / 'tools'}{os.pathsep}{os.environ['PATH']}"
        env = {**os.environ, "PATH": str(path)}
        done = subprocess.run([str(a) for a in command], capture_output=True, text=True,
                              env=env)
        record = out / "record.json"
        data = json.loads(record.read_text()) if record.is_file() else None
        return done, data

    def verdicts(self, data):
        return {check["id"]: check["verdict"] for check in data["checks"]}

    def assert_only_fails(self, fault, failing):
        done, data = self.check(fault=fault)
        failed = [name for name, verdict in self.verdicts(data).items() if verdict == "fail"]
        self.assertEqual(failed, [failing], done.stdout + done.stderr)
        self.assertEqual(done.returncode, 1)
        self.assertFalse(data["required_passed"])

    def test_a_good_build_passes_and_skipped_checks_are_not_passes(self):
        done, data = self.check()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        verdicts = self.verdicts(data)
        self.assertEqual(verdicts.pop("P02"), "not run")
        self.assertEqual(verdicts.pop("P03"), "not run")
        self.assertEqual(set(verdicts.values()), {"pass"}, verdicts)
        self.assertTrue(data["required_passed"])
        reasons = {c["id"]: c["measured"] for c in data["checks"]}
        self.assertIn("--full", reasons["P02"][0])
        self.assertIn("--baseline", reasons["P03"][0])
        self.assertTrue(all(c["expected"] and c["kind"] for c in data["checks"]))
        markdown = (self.dir / "record" / "record.md").read_text()
        self.assertIn("| P02 | budget | not run |", markdown)
        for key in ["checkout commit", "Cargo.lock SHA-256", "rustc", "CPU", "logical cores", "date"]:
            self.assertIn(key, data["environment"])

    def test_parity_mismatch_fails_only_the_pass_check(self):
        self.assert_only_fails("parity", "Q01")

    def test_a_late_cut_fails_only_the_pass_check(self):
        self.assert_only_fails("late_cut", "Q01")

    def test_output_that_depends_on_threads_fails_only_the_thread_check(self):
        # R04 has nothing to record then.
        done, data = self.check(fault="threads")
        verdicts = self.verdicts(data)
        self.assertEqual(verdicts["R02"], "fail", done.stdout)
        self.assertEqual(verdicts["R04"], "not run")
        self.assertEqual([n for n, v in verdicts.items() if v == "fail"], ["R02"])
        self.assertEqual(done.returncode, 1)

    def test_changing_audio_fails_only_the_audio_check(self):
        self.assert_only_fails("audio", "R05")

    def test_accepted_invalid_arguments_fail_only_that_check(self):
        self.assert_only_fails("accepts_invalid", "U02")

    def test_success_reported_for_a_failed_write_fails_only_that_check(self):
        self.assert_only_fails("claims_success", "U03/L01")

    def test_a_gpu_dependency_fails_only_the_dependency_check(self):
        self.cargo("wgpu v26.0.1")
        self.assert_only_fails("", "C01")

    def test_a_required_check_that_did_not_run_is_not_a_pass(self):
        (self.dir / "tools" / "cargo").unlink()
        done, data = self.check(path=self.dir / "tools")
        self.assertEqual(self.verdicts(data)["C01"], "not run", done.stdout)
        self.assertNotIn("fail", self.verdicts(data).values(), done.stderr)
        self.assertEqual(done.returncode, 1)
        self.assertFalse(data["required_passed"])

    def test_a_slower_build_fails_the_budget_without_failing_the_run(self):
        done, data = self.check("--baseline", self.fake("old"), binary=self.fake(fault="slow"))
        self.assertEqual(self.verdicts(data)["P03"], "fail", done.stdout)
        self.assertEqual(done.returncode, 0, done.stderr)
        measured = next(c for c in data["checks"] if c["id"] == "P03")["measured"]
        self.assertIn("CPU ratio", measured[0])

    def test_a_build_of_another_version_fails_the_usage_check(self):
        binary = self.fake()
        binary.write_text(binary.read_text().replace(repr(VERSION), "'9.9.9'"))
        done, data = self.check(binary=binary)
        self.assertEqual(self.verdicts(data)["U01"], "fail", done.stdout)

    @unittest.skipUnless(sys.platform in ("darwin", "linux"), "needs os.wait4")
    def test_full_measures_memory_and_keeps_a_budget_out_of_the_exit_code(self):
        done, data = self.check("--full")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.verdicts(data)["P02"], "pass")
        measured = next(c for c in data["checks"] if c["id"] == "P02")["measured"]
        # The fake is a Python process of some megabytes, far from 2 GB.
        used = int(measured[0].split()[1])
        self.assertTrue(1_000_000 < used < 500_000_000, used)

    def test_changed_output_is_recorded_and_does_not_fail(self):
        done, data = self.check("--baseline", self.fake("old"),
                                binary=self.fake(fault="new_pixels"))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        measured = next(c for c in data["checks"] if c["id"] == "P03")["measured"]
        text = "\n".join(measured)
        # The verdict also depends on CPU time, which two equal fakes can miss under load.
        self.assertIn("CHANGED", text)
        self.assertIn("beauty_0000.png", text)
        self.assertIn("CHANGELOG", text)
        self.assertIn("median CPU", text)

    def test_a_baseline_that_cannot_render_fails_only_the_budget(self):
        broken = self.script(self.dir / "broken", "#!/bin/sh\nexit 1\n")
        done, data = self.check("--baseline", broken)
        self.assertEqual(self.verdicts(data)["P03"], "fail")
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_the_record_names_no_user_host_or_home(self):
        done, data = self.check(fault="audio_error")
        self.assertEqual(self.verdicts(data)["R05"], "fail")
        text = "".join((self.dir / "record" / name).read_text()
                       for name in ["record.json", "record.md"])
        for secret in [str(Path.home()), str(self.dir), "/home/somebody"]:
            self.assertNotIn(secret, text)
        for name in [getpass.getuser(), socket.gethostname()]:
            if len(name) >= 3:
                self.assertNotRegex(text, rf"(?i)(?<![A-Za-z0-9_]){name}(?![A-Za-z0-9_])")
        self.assertIn("$BINARY", text)
        self.assertIn("~/secret", text)

    def test_a_local_record_never_claims_a_release(self):
        done, data = self.check()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(set(data), {"environment", "required_passed", "checks"})
        record = self.dir / "record"
        self.assertIn("Only --release-gate judges a release", done.stdout)
        self.assertIn("do not qualify a release", (record / "record.md").read_text())
        for text in [done.stdout, (record / "record.md").read_text(), json.dumps(data)]:
            self.assertNotRegex(text, r"(?i)release.ready")
        # A record by itself is no evidence for the gate.
        gate = subprocess.run([sys.executable, str(SCRIPT), "--release-gate",
                               "--evidence-dir", str(record)], capture_output=True, text=True)
        self.assertEqual(gate.returncode, 1, gate.stdout + gate.stderr)
        self.assertIn("release ready: false", gate.stdout)

    def test_invalid_arguments_exit_2(self):
        done, data = self.check(binary=self.dir / "missing")
        self.assertEqual((done.returncode, data), (2, None))
        done, _ = self.check("--baseline", self.dir)
        self.assertEqual(done.returncode, 2)
        blocker = self.dir / "file"
        blocker.write_text("keep")
        done, _ = self.check("--out", blocker)
        self.assertEqual(done.returncode, 2)
        self.assertEqual(blocker.read_text(), "keep")


CANDIDATE, BASELINE = "9.1.0", "0.0.1"
CRATE = f"symplect3d-{CANDIDATE}.crate"
SCENES = ["sunset_pole_clouds", "snow_shore_macro"]
GATES = ["SRC01", "R04/R06", "Q03", "COMP01", "LIC01", "PKG01", "REV01", "MAN01"]
JOBS = ["Rust 1.85.0 / Linux", "Rust stable / Linux", "Rust stable / Windows",
        "Python scripts / Linux", "GPU on lavapipe / Linux",
        "Rust stable / macOS"]
HOSTS = {
    "linux-msrv": ("linux", "x86_64", "x86_64-unknown-linux-gnu", "1.85.0"),
    "linux-stable": ("linux", "x86_64", "x86_64-unknown-linux-gnu", "1.99.0"),
    "macos-msrv": ("macos", "aarch64", "aarch64-apple-darwin", "1.85.0"),
    "macos-stable": ("macos", "aarch64", "aarch64-apple-darwin", "1.99.0"),
}
ITEMS = {
    "Q03": ["saved_states", "primary_ray_count", "reverse_order", "resume"],
    "COMP01": ["public_api", "v030_consumer", "json_contract", "tag_audio", "msrv_default",
               "msrv_wgpu", "stable_default", "stable_wgpu"],
    "LIC01": ["source_provenance", "license_texts", "dependency_licenses", "consent",
              "credits_three_languages"],
    "PKG01": ["inventory", "examples_from_package"],
    "REV01": ["independent_review", "human_approval", "mutation_evidence"],
    "MAN01": ["gpu_tests", "visual_review", "cargo_audit", "secret_scan"],
}
# What FAKE writes for one scene, so that the manifests agree with a real local record.
QA = ('{"pass": true, "geometry_parity_mismatch_px": 0, "clay_max_chroma_diff": 0, '
      '"clay_non_neutral_px": 0, "geometry_hash": "00"}')
CONTENT = {"beauty": "{}beauty0", "clay": "{}clay0", "qa": QA, "wav_3s": "{}3",
           "wav_30s": "{}30"}
PROVENANCE = """import os, sys
if os.environ.get("FAKE_PROVENANCE"):
    print(os.environ["FAKE_PROVENANCE"], file=sys.stderr)
    sys.exit(1)
"""


def sha(data):
    return hashlib.sha256(data).hexdigest()


def write_json(path, value):
    path.write_text(json.dumps(value))


def edit(path, change):
    value = json.loads(path.read_text())
    change(value)
    write_json(path, value)


def input_rows():
    return [{"case": scene, "tick": 0, "threads": threads, "repeat": repeat, "kind": kind,
             "path": f"{scene}/{kind}-{threads}-{repeat}"}
            for scene in SCENES for kind in CONTENT
            for threads in [1, 2, 4] for repeat in [1, 2]]


def rehash(host):
    """Make artifacts.json of one host agree with its files again."""
    def change(manifest):
        for row in manifest["artifacts"]:
            path = host / f"{row['case']}/{row['kind']}-{row['threads']}-{row['repeat']}"
            row.update(size=path.stat().st_size, sha256=sha(path.read_bytes()))
    edit(host / "artifacts.json", change)

# Added to a fake build whose renders are to take longer, in CPU time.
BURN = """if command == "render":
    import time
    until = time.process_time() + 0.3
    while time.process_time() < until:
        pass
"""


@unittest.skipIf(os.name == "nt", "the fake builds are scripts with a shebang line")
class ReleaseGateTest(unittest.TestCase):
    """Run the gate in a small repository, on records that the local mode wrote there."""

    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.base = Path(tmp.name).resolve()
        cls.repo = cls.base / "repo"
        (cls.repo / "scripts").mkdir(parents=True)
        for name in ["release_check.py", "compare_artifacts.py", "bench.py"]:
            shutil.copy(SCRIPT.with_name(name), cls.repo / "scripts" / name)
        (cls.repo / "scripts" / "check_provenance.py").write_text(PROVENANCE)
        (cls.repo / "Cargo.toml").write_text(
            f'[package]\nname = "symplect3d"\nversion = "{CANDIDATE}"\n'
            'rust-version = "1.85"\n\n[features]\nwgpu = []\n\n[dependencies]\n')
        (cls.repo / "Cargo.lock").write_text("locked\n")
        (cls.repo / ".gitignore").write_text("__pycache__/\n")
        cls.git("init", "-q")
        cls.git("add", ".")
        cls.git("commit", "-q", "-m", "release")
        cls.git("tag", f"v{BASELINE}")
        cls.main_before = cls.git("rev-parse", "HEAD")
        cls.git("checkout", "-q", "-b", "topic")
        cls.git("commit", "-q", "--allow-empty", "-m", "change")
        cls.pr_head = cls.git("rev-parse", "HEAD")
        cls.git("checkout", "-q", "--detach", cls.main_before)
        cls.git("merge", "-q", "--no-ff", "-m", "candidate", "topic")
        cls.commit = cls.git("rev-parse", "HEAD")
        cls.lock = sha((cls.repo / "Cargo.lock").read_bytes())
        cls.template = cls.base / "evidence"
        cls.build_evidence()

    @classmethod
    def git(cls, *args):
        env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
               "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid"}
        return subprocess.run(["git", *args], cwd=cls.repo, env=env, check=True,
                              capture_output=True, text=True).stdout.strip()

    @classmethod
    def local_record(cls, slower):
        """Run the local mode. The renders of one build, "build" or "old", take much more
        CPU time, which decides the P03 ratio however busy the machine is."""
        tools = cls.base / f"tools-{slower}"
        tools.mkdir()
        out = cls.base / f"local-{slower}"
        scripts = {"cargo": CARGO.format(python=sys.executable, extra="")}
        for name, version in [("build", CANDIDATE), ("old", BASELINE)]:
            scripts[name] = FAKE.format(python=sys.executable, fault="", version=version,
                                        home="", user="", host="")
        marker = "args = dict(zip(rest[::2], rest[1::2]))\n"
        assert marker in scripts[slower]
        scripts[slower] = scripts[slower].replace(marker, marker + BURN)
        for name, text in scripts.items():
            (tools / name).write_text(text)
            (tools / name).chmod(0o755)
        done = subprocess.run(
            [sys.executable, str(cls.repo / "scripts" / "release_check.py"),
             "--binary", str(tools / "build"), "--baseline", str(tools / "old"),
             "--out", str(out)], capture_output=True, text=True,
            env={**os.environ, "PATH": f"{tools}{os.pathsep}{os.environ['PATH']}"})
        if done.returncode:
            raise AssertionError(done.stdout + done.stderr)
        return json.loads((out / "record.json").read_text())

    @classmethod
    def build_evidence(cls):
        record = cls.local_record("old")
        cls.slow_p03 = next(c for c in cls.local_record("build")["checks"] if c["id"] == "P03")
        identity = {"schema_version": 1, "commit": cls.commit, "cargo_lock_sha256": cls.lock}
        cls.template.mkdir()
        inputs = {"settings": {"width": 640, "height": 360, "spp": 1},
                  "artifacts": input_rows()}
        write_json(cls.template / "inputs.json", inputs)
        input_hash = sha((cls.template / "inputs.json").read_bytes())
        for name, (system, arch, target, rustc) in HOSTS.items():
            host = cls.template / "hosts" / name
            rows = []
            for row in inputs["artifacts"]:
                path = host / row["path"]
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(CONTENT[row["kind"]].replace("{}", row["case"]))
                rows.append({k: v for k, v in row.items() if k != "path"})
                rows[-1].update(size=0, sha256="0" * 64)
            write_json(host / "artifacts.json", {
                **identity, "input_set_sha256": input_hash, "os": system, "arch": arch,
                "target": target, "features": [], "artifacts": rows,
                "rustc": {"release": rustc, "commit-hash": "f" * 40, "host": target,
                          "commit-date": "2026-01-01", "LLVM version": "19.1.7"}})
            rehash(host)
            binary = sha(name.encode())
            write_json(host / "build.json", {
                **identity, "rustc": rustc, "target": target, "features": [],
                "rustflags": "", "build_job": f"job-{name}", "binary_sha256": binary,
                "baseline_sha256": record["environment"]["baseline SHA-256"],
                "version": f"symplect3d {CANDIDATE}"})
            machine = "Linux 1.0 x86_64" if system == "linux" else "Darwin 1.0 arm64"
            record["environment"].update({"rustc": f"rustc {rustc} (fake)", "target": target,
                                          "system": machine, "binary SHA-256": binary})
            write_json(host / "record.json", record)
        for gate, items in ITEMS.items():
            data = {**identity, "id": gate, "items": dict.fromkeys(items, "pass")}
            if gate == "PKG01":
                (cls.template / "packages").mkdir()
                data["packages"] = {}
                for name in [CRATE, "symplect3d.zip"]:
                    (cls.template / "packages" / name).write_text(name)
                    data["packages"][name] = sha(name.encode())
            if gate == "REV01":
                data.update(input_set_sha256=input_hash, pr_head=cls.pr_head,
                            tested_merge="b" * 40)
                data["jobs"] = {job: {"result": "pass", "run_id": 7,
                                      "commit": cls.commit if "macOS" in job else "b" * 40}
                                for job in JOBS}
            write_json(cls.template / f"{gate.lower()}.json", data)

    def fresh(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        self.evidence = self.dir / "evidence"
        shutil.copytree(self.template, self.evidence)
        return self.evidence

    def setUp(self):
        self.fresh()

    def gate(self, *args, env=None):
        command = [sys.executable, self.repo / "scripts" / "release_check.py",
                   "--release-gate", "--evidence-dir", self.evidence,
                   "--out", self.dir / "out", *args]
        done = subprocess.run([str(a) for a in command], capture_output=True, text=True,
                              env={**os.environ, **(env or {})}, timeout=120)
        path = self.dir / "out" / "gate.json"
        return done, json.loads(path.read_text()) if path.is_file() else None

    def rejected(self, gate, reason, verdict="fail", env=None):
        """Require exit 1 with the given verdict and reason for one gate."""
        done, data = self.gate(env=env)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertFalse(data["release_ready"])
        found = {g["id"]: g for g in data["gates"]}[gate]
        self.assertEqual(found["verdict"], verdict, found)
        self.assertIn(reason, found["reason"])

    def hosts(self, pattern="*"):
        return sorted((self.evidence / "hosts").glob(pattern))

    def test_full_evidence_passes(self):
        done, data = self.gate()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue(data["release_ready"])
        self.assertEqual([g["id"] for g in data["gates"]], GATES)
        self.assertEqual({g["verdict"] for g in data["gates"]}, {"pass"})
        self.assertEqual(data["candidate"]["commit"], self.commit)
        self.assertEqual({b["id"] for b in data["budgets"]}, {"P02", "P03"})
        self.assertIn("release ready: true", (self.dir / "out" / "gate.md").read_text())

    def test_the_summary_goes_to_the_evidence_directory_without_out(self):
        done = subprocess.run(
            [sys.executable, str(self.repo / "scripts" / "release_check.py"),
             "--release-gate", "--evidence-dir", str(self.evidence)],
            capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue((self.evidence / "gate.json").is_file())

    def test_a_missing_evidence_file_is_not_run(self):
        cases = {"inputs.json": "R04/R06", "q03.json": "Q03", "comp01.json": "COMP01",
                 "lic01.json": "LIC01", "pkg01.json": "PKG01", "rev01.json": "REV01",
                 "man01.json": "MAN01", "hosts/linux-msrv/record.json": "SRC01",
                 "hosts/linux-msrv/build.json": "SRC01",
                 "hosts/macos-stable/artifacts.json": "R04/R06"}
        for name, gate in cases.items():
            with self.subTest(name=name):
                (self.fresh() / name).unlink()
                self.rejected(gate, "missing evidence file", "not run")

    def test_an_empty_evidence_directory_passes_nothing(self):
        shutil.rmtree(self.evidence)
        self.evidence.mkdir()
        done, data = self.gate()
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertNotIn("pass", [g["verdict"] for g in data["gates"]])

    def test_one_architecture_is_not_enough(self):
        for system in ["linux", "macos"]:
            with self.subTest(missing=system):
                self.fresh()
                for host in self.hosts(f"{system}-*"):
                    shutil.rmtree(host)
                self.rejected("R04/R06", "two native runs")

    def test_both_toolchains_are_needed(self):
        for toolchain in ["msrv", "stable"]:
            with self.subTest(missing=toolchain):
                self.fresh()
                for host in self.hosts(f"*-{toolchain}"):
                    shutil.rmtree(host)
                self.rejected("R04/R06", "need runs of both")

    def test_the_same_host_twice(self):
        shutil.copytree(self.hosts("linux-msrv")[0], self.evidence / "hosts" / "again")
        self.rejected("R04/R06", "duplicate host")

    def test_a_stale_binary_or_another_commit(self):
        other = "c" * 40
        cases = [
            ("SRC01", "binary SHA-256", "hosts/linux-msrv/record.json",
             lambda d: d["environment"].update({"binary SHA-256": "d" * 64})),
            ("SRC01", "checkout commit", "hosts/linux-msrv/record.json",
             lambda d: d["environment"].update({"checkout commit": other})),
            ("SRC01", "working tree changed", "hosts/linux-msrv/record.json",
             lambda d: d["environment"].update({"working tree changed": "yes"})),
            ("SRC01", "another toolchain", "hosts/linux-msrv/record.json",
             lambda d: d["environment"].update({"rustc": "rustc 1.99.0 (fake)"})),
            ("SRC01", "stale binary", "hosts/linux-msrv/build.json",
             lambda d: d.update(version="symplect3d 9.0.0")),
            ("SRC01", "another commit", "hosts/linux-msrv/build.json",
             lambda d: d.update(commit=other)),
            ("SRC01", "extra rustflags", "hosts/linux-msrv/build.json",
             lambda d: d.update(rustflags="-C target-cpu=x86-64-v3")),
            ("SRC01", "baseline SHA-256", "hosts/linux-msrv/build.json",
             lambda d: d.update(baseline_sha256="d" * 64)),
            ("SRC01", "another OS or CPU", "hosts/linux-msrv/record.json",
             lambda d: d["environment"].update(system="Linux 1.0 arm64")),
            ("SRC01", "did not pass", "hosts/linux-msrv/record.json",
             lambda d: d.update(required_passed=False)),
            ("SRC01", "disagree", "hosts/linux-msrv/build.json",
             lambda d: d.update(target="x86_64-unknown-linux-musl")),
            ("R04/R06", "another commit", "hosts/macos-msrv/artifacts.json",
             lambda d: d.update(commit=other)),
            ("R04/R06", "another Cargo.lock", "hosts/macos-msrv/artifacts.json",
             lambda d: d.update(cargo_lock_sha256="d" * 64)),
            ("R04/R06", "input_set_sha256", "hosts/macos-msrv/artifacts.json",
             lambda d: d.update(input_set_sha256="d" * 64)),
            ("R04/R06", "features differ", "hosts/macos-msrv/artifacts.json",
             lambda d: d.update(features=["wgpu"])),
            ("REV01", "another commit", "rev01.json", lambda d: d.update(commit=other)),
            ("REV01", "another inputs.json", "rev01.json",
             lambda d: d.update(input_set_sha256="d" * 64)),
            ("REV01", "PR head", "rev01.json", lambda d: d.update(pr_head=other)),
            # Main before the merge is an ancestor, yet its review says nothing about the PR.
            ("REV01", "PR head", "rev01.json",
             lambda d: d.update(pr_head=self.main_before)),
            ("MAN01", "another Cargo.lock", "man01.json",
             lambda d: d.update(cargo_lock_sha256="d" * 64)),
        ]
        for gate, reason, name, change in cases:
            with self.subTest(gate=gate, reason=reason):
                edit(self.fresh() / name, change)
                self.rejected(gate, reason)

    def test_two_hosts_with_one_binary(self):
        first = json.loads((self.hosts("linux-msrv")[0] / "build.json").read_text())
        edit(self.hosts("linux-stable")[0] / "build.json",
             lambda d: d.update(binary_sha256=first["binary_sha256"]))
        self.rejected("SRC01", "same binary")

    def test_a_feature_on_every_host(self):
        for feature in ["wgpu", "nosuchfeature"]:
            with self.subTest(feature):
                self.fresh()
                for host in self.hosts():
                    for name in ["build.json", "artifacts.json"]:
                        edit(host / name, lambda d: d.update(features=[feature]))
                self.rejected("SRC01", "default features")

    def test_a_toolchain_that_is_not_the_msrv_or_newer(self):
        for pattern, release in [("*-stable", "1.50.0"), ("*-stable", "1.85.1"),
                                 ("*-msrv", "1.85.1")]:
            with self.subTest(release=release, hosts=pattern):
                self.fresh()
                for host in self.hosts(pattern):
                    edit(host / "artifacts.json",
                         lambda d: d["rustc"].update(release=release))
                self.rejected("R04/R06", "neither Rust 1.85.0 nor a newer stable")

    def test_a_baseline_that_is_not_the_previous_release(self):
        for tag, commit in [("v99.0.0", self.commit), ("v0.0.0", self.main_before)]:
            with self.subTest(tag):
                self.git("tag", tag, commit)
                self.addCleanup(self.git, "tag", "-d", tag)
                self.fresh()
                for host in self.hosts():
                    edit(host / "record.json", lambda d: d["environment"].update(
                        {"baseline tag": f"{tag} ({commit})"}))
                self.rejected("COMP01", "previous release tag")

    def test_a_check_id_twice(self):
        def add_a_failure(record):
            record["checks"].insert(0, {**record["checks"][0], "verdict": "fail"})
        edit(self.hosts("linux-msrv")[0] / "record.json", add_a_failure)
        done, data = self.gate()
        self.assertEqual((done.returncode, data), (2, None), done.stdout + done.stderr)

    def test_an_earlier_verdict_does_not_survive_a_usage_error(self):
        (self.dir / "out").mkdir()
        (self.dir / "out" / "gate.json").write_text('{"release_ready": true}')
        loop = self.dir / "loop"
        loop.symlink_to(loop)
        for directory in [self.dir / "missing", loop]:
            with self.subTest(directory.name):
                self.evidence = directory
                done, data = self.gate()
                self.assertEqual((done.returncode, data), (2, None), done.stderr)
                self.assertNotIn("Traceback", done.stderr)

    def test_a_checkout_with_changes(self):
        stray = self.repo / "stray"
        stray.write_text("")
        self.addCleanup(stray.unlink)
        self.rejected("SRC01", "has changes")

    def test_one_changed_bit(self):
        relative = "snow_shore_macro/beauty-1-1"
        with self.subTest("a file after its manifest"):
            path = self.hosts("macos-msrv")[0] / relative
            path.write_bytes(path.read_bytes()[:-1] + b"1")
            self.rejected("R04/R06", "files differ from artifacts.json")
        with self.subTest("a digest in a manifest"):
            def flip(manifest):
                row = manifest["artifacts"][0]
                row["sha256"] = f"{int(row['sha256'], 16) ^ 1:064x}"
            edit(self.fresh() / "hosts" / "macos-msrv" / "artifacts.json", flip)
            self.rejected("R04/R06", "files differ from artifacts.json")

    def change_outputs(self, pattern, files):
        for host in self.hosts(pattern):
            for name in files:
                (host / name).write_text("other bytes")
            rehash(host)

    def every_run(self, kind, scene="snow_shore_macro"):
        return [f"{scene}/{kind}-{t}-{r}" for t in [1, 2, 4] for r in [1, 2]]

    def test_outputs_that_differ(self):
        with self.subTest("one host from the others"):
            self.fresh()
            # A state file that record.json knows nothing about, so only the comparison sees it.
            inputs = self.evidence / "inputs.json"
            edit(inputs, lambda d: d["artifacts"].append(
                {"case": "pool", "tick": 60, "threads": 1, "repeat": 1, "kind": "depth",
                 "path": "depth"}))
            input_hash = sha(inputs.read_bytes())
            for host in self.hosts():
                depth = b"\x01" if host.name == "macos-msrv" else b"\x00"
                (host / "depth").write_bytes(depth)
                edit(host / "artifacts.json", lambda d: (
                    d.update(input_set_sha256=input_hash),
                    d["artifacts"].append(
                        {"case": "pool", "tick": 60, "threads": 1, "repeat": 1,
                         "kind": "depth", "size": 1, "sha256": sha(depth)})))
            self.rejected("R04/R06", "Rust 1.85.0: run 1 vs run 2: case=pool")
        with self.subTest("one toolchain from the other"):
            for host in self.hosts("*-stable"):
                (host / "depth").write_bytes(b"\x02")
                edit(host / "artifacts.json",
                     lambda d: d["artifacts"][-1].update(sha256=sha(b"\x02")))
            for host in self.hosts("*-msrv"):
                (host / "depth").write_bytes(b"\x00")
                edit(host / "artifacts.json",
                     lambda d: d["artifacts"][-1].update(sha256=sha(b"\x00")))
            self.rejected("R04/R06", "other toolchain")
        with self.subTest("between threads, alike on every host"):
            self.fresh()
            self.change_outputs("*", ["snow_shore_macro/beauty-4-2"])
            self.rejected("R04/R06", "differs between threads or repeats")
        for kind in ["beauty", "wav_30s"]:
            with self.subTest("not what the checked binary wrote", kind=kind):
                self.fresh()
                self.change_outputs("*", self.every_run(kind))
                self.rejected("R04/R06", f"{kind} is not the output that record.json")

    def test_a_qa_report_that_fails(self):
        path = self.hosts("linux-msrv")[0] / "snow_shore_macro" / "qa-1-1"
        path.write_text(QA.replace('"geometry_parity_mismatch_px": 0',
                                   '"geometry_parity_mismatch_px": 1'))
        self.rejected("Q03", "QA did not pass")

    def test_a_changed_file_set(self):
        for label, reason, change in [
            ("a row less", "missing artifact", lambda rows: rows.pop()),
            ("a row more", "extra artifact", lambda rows: rows.append(
                {**rows[0], "repeat": 3})),
        ]:
            with self.subTest(label):
                edit(self.fresh() / "hosts" / "linux-msrv" / "artifacts.json",
                     lambda d: change(d["artifacts"]))
                # The files still match the reviewed set, so the manifest is what differs.
                self.rejected("R04/R06", "files differ from artifacts.json")
        with self.subTest("a file less"):
            (self.fresh() / "hosts" / "linux-msrv" / "snow_shore_macro" / "qa-1-1").unlink()
            self.rejected("R04/R06", "missing or invalid artifact")
        with self.subTest("a smaller input set on every host"):
            edit(self.fresh() / "inputs.json", lambda d: d.update(
                artifacts=[r for r in d["artifacts"] if r["kind"] != "wav_30s"]))
            self.rejected("R04/R06", "inputs.json needs two repeats")

    def test_failed_provenance(self):
        self.rejected("LIC01", "check_provenance.py --check failed",
                      env={"FAKE_PROVENANCE": "asset hash mismatch"})

    def test_failed_compatibility(self):
        def p03(record):
            return next(c for c in record["checks"] if c["id"] == "P03")
        for reason, verdict, change in [
            ("output changed", "fail", lambda d: p03(d).update(
                measured=["output: CHANGED from the baseline in snow"])),
            ("P03 is not run", "not run", lambda d: p03(d).update(
                verdict="not run", measured=["no --baseline was given"])),
            ("no baseline comparison", "not run", lambda d: p03(d).update(
                measured=["snow_shore_macro, 1 threads: median CPU 1.0 -> 1.0 ms"])),
            ("previous release tag", "fail", lambda d: d["environment"].update(
                {"baseline tag": f"v{CANDIDATE} ({self.commit})"})),
            ("previous release tag", "fail", lambda d: d["environment"].update(
                {"baseline tag": f"v{BASELINE} ({'c' * 40})"})),
        ]:
            with self.subTest(reason=reason):
                edit(self.fresh() / "hosts" / "macos-stable" / "record.json", change)
                self.rejected("COMP01", reason, verdict)
        with self.subTest("API check"):
            edit(self.fresh() / "comp01.json", lambda d: d["items"].update(public_api="fail"))
            self.rejected("COMP01", "failed: public_api")

    def change_check(self, name, **changes):
        """Change one local check in the record of one host."""
        edit(self.hosts("linux-msrv")[0] / "record.json", lambda d: next(
            c for c in d["checks"] if c["id"] == name).update(changes))

    def test_a_failed_memory_budget_does_not_block(self):
        self.change_check("P02", verdict="fail", measured=["snow: 3000000000 bytes"])
        done, data = self.gate()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn({"host": "linux-msrv", "id": "P02", "verdict": "fail"}, data["budgets"])

    def slow_record(self, change=lambda line: line, **changes):
        """Give one host the P03 of a build that is over the CPU budget, on a fresh copy."""
        self.fresh()
        line = change(self.slow_p03["measured"][0])
        self.change_check("P03", **{**self.slow_p03, "measured": [line], **changes})

    def test_a_cpu_time_over_the_budget_does_not_block(self):
        # check_baseline() itself wrote this: the ratio and every other line in one.
        self.assertEqual((self.slow_p03["verdict"], len(self.slow_p03["measured"])), ("fail", 1))
        self.assertRegex(self.slow_p03["measured"][0],
                         r"^worst CPU ratio [0-9.]+ is above 1\.1; output: identical")
        self.slow_record()
        done, data = self.gate()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue(data["release_ready"])
        self.assertIn({"host": "linux-msrv", "id": "P03", "verdict": "fail"}, data["budgets"])
        self.assertIn("linux-msrv P03: fail", (self.dir / "out" / "gate.md").read_text())

    def test_the_output_of_a_cpu_time_over_the_budget_is_still_compared(self):
        line = self.slow_p03["measured"][0]
        found = re.findall(r"reference \S+ \S+: [0-9a-f]{64}", line)
        self.assertEqual(len(found), 6, line)
        for reference in found:
            name, value = reference.rsplit(": ", 1)
            with self.subTest(name):
                flipped = f"{name}: {int(value, 16) ^ 1:064x}"
                self.slow_record(lambda text: text.replace(reference, flipped))
                self.rejected("COMP01", "are not those of R04 for " + name.split(" ", 1)[1])
        with self.subTest("a reference missing"):
            self.slow_record(lambda text: text.replace("; " + found[-1], ""))
            self.rejected("COMP01", "are not those of R04")
        with self.subTest("changed output"):
            self.slow_record(lambda text: text.replace(
                "output: identical to the baseline",
                "output: CHANGED from the baseline in snow_shore_macro qa.json."))
            self.rejected("COMP01", "output changed")
        with self.subTest("no comparison"):
            self.slow_record(lambda text: text.replace("output: identical to the baseline; ", ""))
            self.rejected("COMP01", "no baseline comparison", "not run")
        with self.subTest("R04 did not pass"):
            self.slow_record()
            self.change_check("R04", verdict="fail")
            self.rejected("COMP01", "R04 did not pass")

    def test_any_other_failure_of_p03_blocks(self):
        line = self.slow_p03["measured"][0]
        identical = line.split("; ", 1)[1]
        for label, measured in [
            ("output varies", ["snow_shore_macro qa.json: the current build does not repeat "
                               "its own output"]),
            ("bench.py stopped", [f"bench.py exit code 1: {line}"]),
            ("unmarked lines", [identical]),
            ("a second line", [line, "snow_shore_macro: the baseline used no CPU time"]),
        ]:
            with self.subTest(label):
                self.slow_record()
                self.change_check("P03", measured=measured)
                self.rejected("COMP01", "P03 did not pass")

    def test_an_output_that_is_a_symlink(self):
        script = str(self.repo / "scripts" / "release_check.py")

        def external():
            out = self.earlier_pass()  # A fresh copy, and a summary that is not ours.
            return out.rename(self.dir / "external")

        def untouched(target):
            self.assertEqual(sorted(p.name for p in target.iterdir()),
                             ["gate.json", "gate.md"])
            self.assertEqual((target / "gate.json").read_text(), '{"release_ready": true}')

        report = "evidence/report"
        for label, link, out in [
            ("in the evidence", report, report),
            ("through one in the evidence", report, report + "/new"),
            ("before ..", report, report + "/../external"),
            ("outside the evidence", "linked", "linked"),
        ]:
            for extra in [[], ["--unknown"], ["--release-gate=true"]]:
                with self.subTest(label, extra=extra):
                    target = external()
                    (self.dir / link).symlink_to(target)
                    # pathlib keeps "..", so the gate gets it as written.
                    done, _ = self.gate("--out", self.dir / out, *extra)
                    self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                    untouched(target)
        with self.subTest("no --evidence-dir"):
            target = external()
            (self.evidence / "report").symlink_to(target)
            done = subprocess.run([sys.executable, script, "--release-gate", "--out",
                                   str(self.evidence / "report")], capture_output=True)
            self.assertEqual(done.returncode, 2, done.stderr)
            untouched(target)
        with self.subTest("to the evidence itself"):
            self.fresh()
            (self.dir / "linked").symlink_to(self.evidence)
            done, _ = self.gate("--out", self.dir / "linked")
            self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
            self.assertFalse((self.evidence / "gate.json").exists())
        with self.subTest("a link above both"):
            self.fresh()
            alias = self.dir / "alias"
            alias.symlink_to(self.dir, target_is_directory=True)
            done, _ = self.gate("--evidence-dir", alias / "evidence", "--out", alias / "out")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_metrics_of_a_check_that_did_not_pass(self):
        # The measured lines stay as they were, as if a new verdict sat beside old numbers.
        for check, gate in [("R04", "R04/R06"), ("R05", "R04/R06"), ("R04", "COMP01"),
                            ("P03", "COMP01")]:
            for verdict, found, reason in [("not run", "not run", "is not run"),
                                           ("fail", "fail", "did not pass")]:
                with self.subTest(check=check, gate=gate, verdict=verdict):
                    self.fresh()
                    self.change_check(check, verdict=verdict)
                    self.rejected(gate, f"linux-msrv: {check} {reason}", found)

    def test_a_reference_digest_one_bit_off(self):
        def lines(record):
            return next(c for c in record["checks"] if c["id"] == "P03")["measured"]

        def flip(record, keep=False):
            measured = lines(record)
            at = next(i for i, line in enumerate(measured)
                      if line.startswith("reference snow_shore_macro clay_0000.png: "))
            name, value = measured[at].rsplit(": ", 1)
            changed = f"{name}: {int(value, 16) ^ 1:064x}"
            if keep:
                measured.insert(at, changed)
            else:
                measured[at] = changed

        for label, reason, change in [
            ("flipped", "reference digests are not those of R04 for snow_shore_macro clay",
             flip),
            ("absent", "reference digests are not those of R04", lambda d: lines(d).remove(
                next(line for line in lines(d) if line.startswith("reference ")))),
            ("twice", "two digests for one file", lambda d: flip(d, keep=True)),
        ]:
            with self.subTest(label):
                edit(self.fresh() / "hosts" / "linux-msrv" / "record.json", change)
                self.rejected("COMP01", reason)

    def test_a_baseline_of_another_version(self):
        edit(self.hosts("linux-msrv")[0] / "record.json",
             lambda d: d["environment"].update({"baseline version": "symplect3d 0.0.0"}))
        self.rejected("COMP01", f"does not report version {BASELINE}")

    def only_the_entry_is_wrong(self, reason):
        done, data = self.gate()
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertEqual({g["verdict"] for g in data["gates"]}, {"fail"}, data["gates"])
        for gate in data["gates"]:
            self.assertIn(reason, gate["reason"])

    def test_a_symlink_or_special_file_in_the_evidence(self):
        def link(name):
            def change(evidence):
                # The target has the same content, so only the link itself is wrong.
                outside = self.dir / "outside"
                (evidence / name).rename(outside)
                (evidence / name).symlink_to(outside)
            return name, change

        def fifo(name):
            def change(evidence):
                (evidence / name).unlink(missing_ok=True)
                os.mkfifo(evidence / name)
            return name, change

        cases = [link("hosts/linux-msrv"), link("hosts/linux-msrv/record.json"),
                 link("hosts/linux-msrv/snow_shore_macro/beauty-1-1"), link("hosts"),
                 link("q03.json"), link("inputs.json"), link("packages"),
                 link("packages/symplect3d.zip"), link(f"packages/{CRATE}"),
                 fifo("hosts/linux-msrv/record.json"),
                 fifo("hosts/linux-msrv/snow_shore_macro/beauty-1-1"),
                 fifo("packages/symplect3d.zip"), fifo("q03.json"), fifo("unlisted")]
        for name, change in cases:
            with self.subTest(name=name, kind=change.__qualname__.split(".")[-3]):
                change(self.fresh())
                self.only_the_entry_is_wrong(f"symlink or special file: {name}")

    def test_a_directory_where_a_file_belongs(self):
        for name, gate in [("q03.json", "Q03"), ("inputs.json", "R04/R06"),
                           ("hosts/linux-msrv/record.json", "SRC01"),
                           ("packages/symplect3d.zip", "PKG01")]:
            with self.subTest(name):
                path = self.fresh() / name
                path.unlink()
                path.mkdir()
                self.rejected(gate, "is not a regular file")

    def test_an_account_name_in_an_id(self):
        account = dict.fromkeys(["LOGNAME", "USER", "LNAME", "USERNAME"], "ALICE")
        for kind in ["budget", "required", "informational"]:
            with self.subTest(kind):
                edit(self.fresh() / "hosts" / "linux-msrv" / "record.json",
                     lambda d: d["checks"].append(
                         {"id": "ALICE", "kind": kind, "verdict": "pass",
                          "expected": "", "measured": [], "commands": []}))
                done, data = self.gate(env=account)
                self.assertEqual((done.returncode, data), (2, None), done.stderr)
                self.assertNotIn("alice", (done.stdout + done.stderr).lower())
                self.assertFalse((self.dir / "out" / "gate.md").exists())
        with self.subTest("an entry that is named in a reason"):
            (self.fresh() / "my_ALICE_notes").symlink_to(self.dir)
            done, data = self.gate(env=account)
            self.assertEqual(done.returncode, 1, done.stderr)
            self.assertIn("symlink or special file: an entry", data["gates"][0]["reason"])
            text = done.stdout + done.stderr + (self.dir / "out" / "gate.md").read_text()
            self.assertNotIn("alice", (text + json.dumps(data)).lower())

    def test_a_repeated_key_in_a_qa_report(self):
        # A report that record.json knows nothing about, the same bytes on every host.
        report = QA.replace('"pass": true', '"pass": false, "pass": true')
        self.assertNotEqual(report, QA)
        row = {"case": "pool", "tick": 60, "threads": 1, "repeat": 1, "kind": "qa"}
        inputs = self.evidence / "inputs.json"
        edit(inputs, lambda d: d["artifacts"].append({**row, "path": "extra"}))
        input_hash = sha(inputs.read_bytes())
        edit(self.evidence / "rev01.json", lambda d: d.update(input_set_sha256=input_hash))
        for host in self.hosts():
            (host / "extra").write_text(report)
            edit(host / "artifacts.json", lambda d: (
                d.update(input_set_sha256=input_hash),
                d["artifacts"].append({**row, "size": len(report),
                                       "sha256": sha(report.encode())})))
        done, data = self.gate()
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        verdicts = {g["id"]: g["verdict"] for g in data["gates"]}
        self.assertEqual(verdicts.pop("Q03"), "fail")
        self.assertEqual(set(verdicts.values()), {"pass"}, verdicts)

    def test_a_wrong_type_is_a_schema_error_whatever_else_fails(self):
        def job(**changes):
            return lambda d: d["jobs"]["Rust stable / Linux"].update(changes)

        cases = [("rev01.json", lambda d: d.update(input_set_sha256=5)),
                 ("rev01.json", lambda d: d.update(pr_head=5)),
                 ("rev01.json", lambda d: d.update(tested_merge=[])),
                 ("rev01.json", job(commit=5)), ("rev01.json", job(run_id="7")),
                 ("rev01.json", job(result=True)),
                 ("pkg01.json", lambda d: d.update(packages=[])),
                 ("pkg01.json", lambda d: d["packages"].update({CRATE: 5})),
                 ("hosts/linux-msrv/record.json",
                  lambda d: d["environment"].update({"baseline tag": 5})),
                 ("hosts/linux-msrv/artifacts.json", lambda d: d.update(arch=5)),
                 ("hosts/linux-msrv/artifacts.json", lambda d: d.update(os=[])),
                 ("hosts/linux-msrv/artifacts.json", lambda d: d["rustc"].update(host=5)),
                 ("hosts/linux-msrv/artifacts.json",
                  lambda d: d.update(arch="riscv64", features=5)),
                 ("hosts/linux-msrv/artifacts.json",
                  lambda d: (d.update(target="other"), d["artifacts"][0].update(size="1"))),
                 ("hosts/linux-msrv/artifacts.json",
                  lambda d: d["artifacts"].extend([d["artifacts"][0],
                                                   {**d["artifacts"][0], "tick": "0"}])),
                 ("hosts/linux-msrv/build.json", lambda d: d.update(rustflags=5))]
        # Each of these would end a gate with 1 before it reached the field.
        first = {"rev01.json": lambda: edit(
                     self.evidence / "rev01.json",
                     lambda d: d["items"].update(human_approval="fail")),
                 "pkg01.json": lambda: edit(
                     self.evidence / "pkg01.json",
                     lambda d: d["items"].update(inventory="not run")),
                 "hosts": lambda: (self.evidence / "inputs.json").unlink()}
        for number, (name, change) in enumerate(cases):
            for failing in [False, True]:
                with self.subTest(number=number, name=name, another_failure=failing):
                    edit(self.fresh() / name, change)
                    env = None
                    if failing:
                        first[name.split("/")[0]]()
                        env = {"FAKE_PROVENANCE": "asset hash mismatch"}
                    done, data = self.gate(env=env)
                    self.assertEqual((done.returncode, data), (2, None),
                                     done.stdout + done.stderr)

    def test_a_schema_error_behind_an_earlier_failure(self):
        # A gate stops at its first failure and never opens these files itself.
        with self.subTest("lic01.json behind a failed provenance check"):
            edit(self.fresh() / "lic01.json", lambda d: d.update(commit=5))
            done, data = self.gate(env={"FAKE_PROVENANCE": "asset hash mismatch"})
            self.assertEqual((done.returncode, data), (2, None), done.stdout + done.stderr)
        with self.subTest("a later host behind a failed one"):
            evidence = self.fresh()
            edit(evidence / "hosts" / "linux-msrv" / "artifacts.json",
                 lambda d: d.update(arch="riscv64"))
            edit(evidence / "hosts" / "macos-stable" / "record.json",
                 lambda d: d["environment"].update({"baseline tag": 5}))
            done, data = self.gate()
            self.assertEqual((done.returncode, data), (2, None), done.stdout + done.stderr)

    def earlier_pass(self):
        """A summary that says ready, as a passing run leaves it."""
        out = self.fresh().parent / "out"
        out.mkdir()
        (out / "gate.json").write_text('{"release_ready": true}')
        (out / "gate.md").write_text("- release ready: true")
        return out

    def test_an_output_behind_a_chain_of_symlinks(self):
        report, chain = "evidence/report", "L/sub"
        for label, links, out in [
            ("two hops", {report: "external", "L": report}, chain),
            ("relative targets", {report: "../external", "L": report}, chain),
            ("three hops", {report: "external", "M": report, "L": "M"}, chain),
            ("into the evidence", {report: "external", "L": "evidence"}, "L/report/sub"),
            ("a loop", {"L": "M", "M": "L"}, chain),
        ]:
            for extra in [[], ["--unknown"]]:
                with self.subTest(label, extra=extra):
                    earlier = self.earlier_pass()
                    (self.dir / "external").mkdir()
                    target = earlier.rename(self.dir / "external" / "sub")
                    for link, to in links.items():
                        # A target that starts with ".." stays relative.
                        (self.dir / link).symlink_to(to if to[0] == "." else self.dir / to)
                    done, _ = self.gate("--out", self.dir / out, *extra)
                    self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                    self.assertEqual(sorted(p.name for p in target.iterdir()),
                                     ["gate.json", "gate.md"])
                    self.assertEqual((target / "gate.json").read_text(),
                                     '{"release_ready": true}')
        with self.subTest("a chain outside the evidence"):
            self.fresh()
            (self.dir / "M").symlink_to(self.dir, target_is_directory=True)
            (self.dir / "L").symlink_to("M", target_is_directory=True)
            done, _ = self.gate("--out", self.dir / "L" / "out")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_a_wrong_evidence_directory_below_a_link(self):
        script = str(self.repo / "scripts" / "release_check.py")
        for label, evidence, reason in [
            ("mistyped", "typo", "--evidence-dir: not a directory"),
            ("a file", "evidence/inputs.json", "--evidence-dir: not a directory"),
            ("none", None, "--release-gate needs --evidence-dir"),
        ]:
            for extra in [[], ["--unknown"]]:
                with self.subTest(label, extra=extra):
                    out = self.earlier_pass()
                    # As /tmp is on macOS: a link above everything, left unresolved.
                    alias = self.dir / "alias"
                    alias.symlink_to(self.dir, target_is_directory=True)
                    command = [sys.executable, script, "--release-gate",
                               "--out", str(alias / "out"), *extra]
                    if evidence:
                        command += ["--evidence-dir", str(alias / evidence)]
                    done = subprocess.run(command, capture_output=True, text=True, timeout=120)
                    self.assertEqual(done.returncode, 2, done.stderr)
                    self.assertIn(reason if not extra else "--unknown", done.stderr)
                    self.assertEqual(list(out.iterdir()), [])

    def test_a_rejected_run_leaves_no_earlier_summary(self):
        script = str(self.repo / "scripts" / "release_check.py")
        for extra in [["--full"], ["--binary", script], ["--baseline", script],
                      ["--unknown"], ["--binary"], ["--release-gate=true"],
                      ["--release-gate="], ["--=x"], ["--out"]]:
            with self.subTest(extra):
                out = self.earlier_pass()
                done, data = self.gate(*extra)
                self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                self.assertEqual(list(out.iterdir()), [])
        # The other spellings argparse takes, each without the ones self.gate() passes.
        for names in [["--release-gate", "--evidence-dir=", "--out="],
                      ["--rel", "--evi=", "--ou="], ["--rel", "--evi", "--ou"]]:
            with self.subTest(names):
                out = self.earlier_pass()
                command = [sys.executable, script, names[0], "--unknown"]
                for name, path in zip(names[1:], [self.evidence, out]):
                    command += [name + str(path)] if name.endswith("=") else [name, str(path)]
                done = subprocess.run(command, capture_output=True, text=True)
                self.assertEqual(done.returncode, 2, done.stderr)
                self.assertEqual(list(out.iterdir()), [])
        with self.subTest("no --evidence-dir"):
            out = self.earlier_pass()
            done = subprocess.run([sys.executable, script, "--release-gate", "--out", str(out)],
                                  capture_output=True, text=True)
            self.assertEqual(done.returncode, 2, done.stderr)
            self.assertEqual(list(out.iterdir()), [])
        with self.subTest("--help"):
            out = self.earlier_pass()
            done, _ = self.gate("--help")
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(len(list(out.iterdir())), 2)

    def test_a_directory_in_place_of_a_summary(self):
        for blocked, other in [("gate.md", "gate.json"), ("gate.json", "gate.md")]:
            with self.subTest(blocked):
                out = self.earlier_pass()
                (out / blocked).unlink()
                (out / blocked).mkdir()
                done, _ = self.gate()
                self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                self.assertFalse((out / other).exists())
                self.assertNotIn("release ready", done.stdout)

    def test_a_summary_is_written_whole_or_not_at_all(self):
        spec = importlib.util.spec_from_file_location("release_check_under_test", SCRIPT)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        summary = {"schema_version": 1, "release_ready": True, "candidate": {},
                   "gates": [], "budgets": []}
        real = os.replace
        for failing in ["gate.md", "gate.json"]:
            with self.subTest(failing=failing):
                out = self.earlier_pass()

                def replace(source, target):
                    if Path(target).name == failing:
                        raise OSError("disk full")
                    real(source, target)

                with mock.patch.object(module.os, "replace", replace):
                    with self.assertRaises(OSError):
                        module.write_summary(out, summary)
                self.assertEqual(list(out.iterdir()), [])
        out = self.earlier_pass()
        module.write_summary(out, summary)
        self.assertEqual(sorted(p.name for p in out.iterdir()), ["gate.json", "gate.md"])

    def test_a_required_item_that_did_not_run(self):
        for gate, items in ITEMS.items():
            for label, change in [("not run", lambda d: d.update({items[-1]: "not run"})),
                                  ("absent", lambda d: d.pop(items[-1]))]:
                with self.subTest(gate=gate, case=label):
                    edit(self.fresh() / f"{gate.lower()}.json", lambda d: change(d["items"]))
                    self.rejected(gate, f"not run: {items[-1]}", "not run")
        for label, change in [("verdict", lambda c: c[0].update(verdict="not run")),
                              ("absent", lambda c: c.pop(0))]:
            with self.subTest("local check", case=label):
                edit(self.fresh() / "hosts" / "linux-msrv" / "record.json",
                     lambda d: change(d["checks"]))
                self.rejected("SRC01", "local checks not run: Q01", "not run")

    def test_ci_jobs(self):
        cases = [
            ("is not recorded", "not run", lambda j: j.pop("Rust stable / macOS")),
            ("did not run", "not run",
             lambda j: j["Rust stable / Linux"].update(result="not run")),
            ("failed", "fail", lambda j: j["Rust stable / Linux"].update(result="fail")),
            ("another commit", "fail",
             lambda j: j["Rust stable / Linux"].update(commit="c" * 40)),
            # The macOS job runs on main, so the merge commit of the PR is not enough.
            ("another commit", "fail",
             lambda j: j["Rust stable / macOS"].update(commit="b" * 40)),
        ]
        # The GPU job counts like the others.
        gpu = "GPU on lavapipe / Linux"
        cases += [
            (f"{gpu} is not recorded", "not run", lambda j: j.pop(gpu)),
            (f"{gpu} did not run", "not run", lambda j: j[gpu].update(result="not run")),
            (f"{gpu} failed", "fail", lambda j: j[gpu].update(result="fail")),
            (f"{gpu} tested another commit", "fail",
             lambda j: j[gpu].update(commit="c" * 40)),
        ]
        for reason, verdict, change in cases:
            with self.subTest(reason=reason):
                edit(self.fresh() / "rev01.json", lambda d: change(d["jobs"]))
                self.rejected("REV01", reason, verdict)

    def test_the_job_names_are_those_of_the_workflows(self):
        workflows = SCRIPT.parent.parent / ".github" / "workflows"
        text = "".join((workflows / name).read_text()
                       for name in ["checks.yml", "macos.yml"])
        for job in JOBS:
            toolchain_job = re.sub(r"(1\.85\.0|stable) / Linux", "${{ matrix.toolchain }} / Linux",
                                   job)
            windows_job = job.replace("Windows", "${{ matrix.name }}")
            self.assertTrue(any(f"name: {name}\n" in text
                                for name in [job, toolchain_job, windows_job]), job)

    def test_changed_packages(self):
        for reason, change in [
            ("differs from pkg01.json",
             lambda root: (root / "symplect3d.zip").write_text("other")),
            ("list different files", lambda root: (root / "extra.zip").write_text("x")),
            ("list different files", lambda root: (root / CRATE).unlink()),
        ]:
            with self.subTest(reason=reason):
                change(self.fresh() / "packages")
                self.rejected("PKG01", reason)
        with self.subTest("a crate of another version"):
            def older(record):
                value = record["packages"].pop(CRATE)
                record["packages"]["symplect3d-9.0.0.crate"] = value
            packages = self.fresh() / "packages"
            (packages / CRATE).rename(packages / "symplect3d-9.0.0.crate")
            edit(self.evidence / "pkg01.json", older)
            self.rejected("PKG01", f"needs {CRATE}")

    def test_usage_errors_exit_2(self):
        script = str(self.repo / "scripts" / "release_check.py")
        gate = ["--release-gate", "--evidence-dir", str(self.evidence)]
        for args in [["--release-gate"], ["--evidence-dir", str(self.evidence)],
                     ["--release-gate", "--evidence-dir", str(self.dir / "missing")],
                     [*gate, "--full"], [*gate, "--binary", script],
                     [*gate, "--baseline", script], [*gate, "--unknown"],
                     [*gate, "--out", script], []]:
            with self.subTest(args=args[:1] + args[3:]):
                done = subprocess.run([sys.executable, script, *args], capture_output=True,
                                      text=True, cwd=self.dir)
                self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                self.assertFalse((self.evidence / "gate.json").exists())

    def test_evidence_that_breaks_its_schema_exits_2(self):
        cases = {
            "not JSON": ("comp01.json", "{"),
            "a field twice": ("man01.json", '{"id": 1, "id": 1}'),
            "a list": ("rev01.json", "[]"),
            "no manifest fields": ("hosts/linux-msrv/artifacts.json", "{}"),
            "no build fields": ("hosts/linux-msrv/build.json", "{}"),
            "no checks": ("hosts/linux-msrv/record.json", "{}"),
            "input set": ("inputs.json", "{}"),
        }
        changes = {
            "unknown item": ("man01.json", lambda d: d["items"].update(other="pass")),
            "unknown result": ("man01.json", lambda d: d["items"].update(gpu_tests=True)),
            "schema version": ("man01.json", lambda d: d.update(schema_version=True)),
            "another id": ("man01.json", lambda d: d.update(id="Q03")),
            "extra field": ("man01.json", lambda d: d.update(note="")),
            "commit type": ("q03.json", lambda d: d.update(commit=5)),
            "no required_passed": ("hosts/linux-msrv/record.json",
                                   lambda d: d.pop("required_passed")),
            "unknown job": ("rev01.json", lambda d: d["jobs"].update(other={})),
        }
        for label in [*cases, *changes]:
            with self.subTest(label):
                self.fresh()
                # A verdict of an earlier run must not stay.
                (self.dir / "out").mkdir()
                (self.dir / "out" / "gate.json").write_text('{"release_ready": true}')
                if label in cases:
                    (self.evidence / cases[label][0]).write_text(cases[label][1])
                else:
                    edit(self.evidence / changes[label][0], changes[label][1])
                done, data = self.gate()
                self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
                self.assertIsNone(data)

    def test_the_output_names_no_user_or_path(self):
        user, host = getpass.getuser(), socket.gethostname()
        # Put together here, so that the source holds no home path.
        private = [str(Path.home()), str(self.dir), "/".join(["", "Users", "somebody"]),
                   "/".join(["", "home", "somebody"])]
        message = " ".join([*private, user, host])
        record = self.hosts("linux-msrv")[0] / "record.json"
        edit(record, lambda d: (d["environment"].update({"checkout commit": message}),
                                d["checks"][0].update(measured=[message])))
        edit(self.hosts("linux-stable")[0] / "build.json",
             lambda d: d.update(rustflags=message, version=message))
        done, _ = self.gate(env={"FAKE_PROVENANCE": f"{message} could not be read"})
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        texts = [done.stdout, done.stderr] + [(self.dir / "out" / name).read_text()
                                              for name in ["gate.json", "gate.md"]]
        self.assertIn("check_provenance.py", texts[2])
        # A check ID would reach the summary, so only the form of the local record passes.
        self.fresh()
        edit(self.hosts("linux-msrv")[0] / "record.json",
             lambda d: d["checks"][0].update(id=message, verdict="fail"))
        done, data = self.gate()
        self.assertEqual((done.returncode, data), (2, None), done.stderr)
        texts += [done.stdout, done.stderr]
        # A host directory or a case named after the account stops the run.
        if len(user) >= 3:
            self.fresh()
            self.hosts("linux-msrv")[0].rename(self.evidence / "hosts" / user)
            done, data = self.gate()
            self.assertEqual((done.returncode, data), (2, None), done.stderr)
            texts += [done.stdout, done.stderr]
        text = "\n".join(texts)
        for secret in [*private, "/".join(["", "Users", ""]), "/".join(["", "home", ""])]:
            self.assertNotIn(secret, text)
        for name in [user, host]:
            if len(name) >= 3:
                self.assertNotRegex(text,
                                    rf"(?i)(?<![A-Za-z0-9_]){re.escape(name)}(?![A-Za-z0-9_])")


if __name__ == "__main__":
    unittest.main()
