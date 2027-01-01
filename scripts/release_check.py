#!/usr/bin/env python3
"""Run the release acceptance checks against a release build and write a record.

The record (record.json and record.md in --out) names each command, the expected
condition, the measured value and a verdict: pass, fail or not run. See
docs/release-checks.md. This local record never qualifies a release on its own.

With --release-gate, no build or render runs. The evidence of all hosts in --evidence-dir
is judged against the checkout, and gate.json and gate.md are written to --out.
Exit codes: 0 every required check passed, 1 a required check failed or did not run,
2 invalid arguments or, with --release-gate, evidence that breaks its schema or an --out
that cannot take the summary."""

import argparse
import datetime
import getpass
import hashlib
import json
import os
import platform
import re
import shlex
import socket
import subprocess
import sys
import tempfile
from functools import partial
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH = Path(__file__).resolve().with_name("bench.py")
SCENES = ["sunset_pole_clouds", "snow_shore_macro"]
# The first frame after each cut of the 30-second timeline at 30 fps, and whether it is Clay.
CUTS = [(240, True), (390, False), (630, True), (750, False)]
RSS_LIMIT = 2_000_000_000  # bytes
CPU_RATIO_LIMIT = 1.10  # Room for the noise of a shared host.
TIMEOUT = 900  # seconds, so that a hung build cannot hang the check


class Failed(Exception):
    pass


class NotRun(Exception):
    pass


def require(condition, message):
    if not condition:
        raise Failed(message)


def tail(text):
    # Whole lines: a cut inside a path or name would slip past the redaction.
    return " ".join(text.strip().splitlines()[-3:])


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class Redactor:
    """Replace paths and names that identify the machine or its user."""

    def __init__(self, paths):
        spellings = []
        for path, label in paths + [(Path.home(), "~")]:
            for spelling in {str(path), os.path.realpath(path)}:
                if len(spelling) > 1:
                    spellings.append((spelling, label))
        # Longest first, so that a directory inside the home directory keeps its own label.
        self.paths = sorted(spellings, key=lambda item: len(item[0]), reverse=True)
        names = []
        host = socket.gethostname()
        names += [(host, "<host>"), (host.split(".")[0], "<host>")]
        try:
            names.append((getpass.getuser(), "<user>"))
        except (OSError, KeyError, ImportError):
            pass
        self.names = [(name, label) for name, label in names if len(name) >= 3]

    def __call__(self, text):
        for path, label in self.paths:
            text = text.replace(path, label)
        # Home directories of other accounts, for example in a message from a build.
        text = re.sub(r"(/Users|/home|[A-Za-z]:\\Users)[/\\][^/\\\s:'\"]+", "~", text)
        for name, label in self.names:
            text = re.sub(rf"(?<![A-Za-z0-9_]){re.escape(name)}(?![A-Za-z0-9_])",
                          label, text, flags=re.IGNORECASE)
        return text


class Check:
    """Runs the commands of one check and remembers them."""

    def __init__(self, redact, work):
        self.redact = redact
        self.work = work
        self.commands = []

    def note(self, command, threads=None, shown=None):
        line = shlex.join(str(part) for part in (shown or command))
        # Quoting would hide the labels from a reader who wants to substitute them.
        line = re.sub(r"'(\$[A-Z]+[^' ]*)'", r"\1", self.redact(line))
        if threads:
            line = f"RAYON_NUM_THREADS={threads} {line}"
        self.commands.append(line)

    def run(self, command, threads=None, cwd=None, shown=None):
        self.note(command, threads, shown)
        env = dict(os.environ)
        if threads:
            env["RAYON_NUM_THREADS"] = str(threads)
        return subprocess.run([str(part) for part in command], capture_output=True, text=True,
                              errors="replace", env=env, cwd=cwd, timeout=TIMEOUT)

    def succeed(self, command, **options):
        done = self.run(command, **options)
        require(done.returncode == 0,
                f"exit code {done.returncode}: {tail(done.stderr)}")
        return done

    def directory(self, name):
        path = self.work / name
        path.mkdir(parents=True)
        return path


def render(check, binary, scene, out, *options, threads=None):
    check.succeed([binary, "render", "--scene", scene, *options,
                   "--out", out, "--qa-json", out / "qa.json"], threads=threads)


def unique_keys(pairs):
    # json keeps the last value of a repeated key, which would hide a "pass": false.
    found = dict(pairs)
    if len(found) != len(pairs):
        raise ValueError("a JSON key is repeated")
    return found


def read_qa(path):
    report = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)
    require(report["pass"] is True
            and report["geometry_parity_mismatch_px"] == 0
            and report["clay_max_chroma_diff"] == 0
            and report["clay_non_neutral_px"] == 0,
            f"{path.name}: pass={report['pass']}, "
            f"parity mismatch={report['geometry_parity_mismatch_px']} px, "
            f"Clay chroma={report['clay_max_chroma_diff']}")
    return report


def check_passes(check, args):
    measured = []
    for scene in SCENES:
        out = check.directory(f"q01/{scene}")
        render(check, args.binary, scene, out, "--pass", "both",
               "--width", 640, "--height", 360)
        report = read_qa(out / "qa.json")
        require(digest(out / "beauty_0000.png") != digest(out / "clay_0000.png"),
                f"{scene}: Beauty and Clay are the same file")
        measured.append(f"{scene}: QA pass, parity 0 px, Clay chroma 0, "
                        f"geometry_hash {report['geometry_hash']}")
        for boundary, enters_clay in CUTS:
            frames = [boundary - 1, boundary]
            options = ["--width", 160, "--height", 90, "--frame", frames[0], "--frames", 2]
            both = check.directory(f"q01/{scene}/{boundary}/both")
            timeline = check.directory(f"q01/{scene}/{boundary}/timeline")
            render(check, args.binary, scene, both, "--pass", "both", *options)
            render(check, args.binary, scene, timeline, "--pass", "timeline", *options)
            for frame in frames:
                is_clay = (frame == boundary) == enters_clay
                beauty = digest(both / f"beauty_{frame:04d}.png")
                clay = digest(both / f"clay_{frame:04d}.png")
                require(beauty != clay, f"{scene}: frame {frame} has Beauty equal to Clay")
                require(digest(timeline / f"timeline_{frame:04d}.png")
                        == (clay if is_clay else beauty),
                        f"{scene}: timeline frame {frame} is not "
                        f"{'Clay' if is_clay else 'Beauty'}")
                for directory in (both, timeline):
                    read_qa(directory / f"qa_{frame:04d}.json")
        measured.append(f"{scene}: cuts before frames "
                        f"{', '.join(str(frame) for frame, _ in CUTS)} switch in one frame")
    return measured


def check_threads(check, args, hashes):
    measured = []
    for scene in SCENES:
        first = None
        for threads in args.thread_counts:
            out = check.directory(f"r02/{scene}/{threads}")
            render(check, args.binary, scene, out, "--pass", "both",
                   "--width", 640, "--height", 360, threads=threads)
            found = {name: digest(out / name)
                     for name in ["beauty_0000.png", "clay_0000.png", "qa.json"]}
            first = first or found
            changed = [name for name in found if found[name] != first[name]]
            require(not changed,
                    f"{scene}: {', '.join(changed)} differ at {threads} threads")
        hashes[scene] = first
        measured.append(f"{scene}: one SHA-256 per file at "
                        f"{'/'.join(map(str, args.thread_counts))} threads")
    return measured


def check_hashes(hashes):
    if len(hashes) != len(SCENES):
        raise NotRun("R02 did not finish, so there are no hashes to record")
    return [f"{scene} {name}: {value}"
            for scene, files in hashes.items() for name, value in files.items()]


def check_audio(check, args):
    measured = []
    for scene in SCENES:
        for seconds in [3, 30]:
            path = check.directory(f"r05/{scene}/{seconds}") / "ambience.wav"
            found = []
            for _ in range(3):
                check.succeed([args.binary, "audio", "--scene", scene,
                               "--duration", seconds, "--out", path])
                found.append(digest(path))
                # Remove it, so that a later run cannot pass with this file.
                path.unlink()
            require(len(set(found)) == 1, f"{scene} {seconds} s: repeats differ")
            measured.append(f"{scene} {seconds} s, 3 runs: {found[0]}")
    return measured


def peak_rss(check, command):
    """Peak resident set size of one child process in bytes."""
    check.note(command)
    log = check.work / "p02.log"
    with open(log, "wb") as errors:
        child = subprocess.Popen([str(part) for part in command],
                                 stdout=subprocess.DEVNULL, stderr=errors)
        _, status, usage = os.wait4(child.pid, 0)
    child.returncode = os.waitstatus_to_exitcode(status)
    require(child.returncode == 0,
            f"exit code {child.returncode}: {tail(log.read_text(errors='replace'))}")
    # Linux counts in KiB, macOS in bytes.
    return usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)


def check_memory(check, args):
    if not args.full:
        raise NotRun("--full was not given")
    if sys.platform not in ("darwin", "linux") or not hasattr(os, "wait4"):
        raise NotRun(f"peak memory is not measured on {sys.platform}")
    measured = []
    for scene in SCENES:
        out = check.directory(f"p02/{scene}")
        used = peak_rss(check, [args.binary, "render", "--scene", scene, "--pass", "both",
                                "--width", 3840, "--height", 2160, "--out", out])
        for name in ["beauty_0000.png", "clay_0000.png"]:
            require((out / name).is_file(), f"{scene}: {name} was not written")
        measured.append(f"{scene}: {used} bytes ({used / 2**20:.0f} MiB)")
        require(used < RSS_LIMIT, f"{scene}: {used} bytes is not below {RSS_LIMIT}")
    return measured


def check_baseline(check, args):
    if not args.baseline:
        raise NotRun("no --baseline was given")
    report = check.work / "bench.json"
    command = [sys.executable, BENCH, "--binary", args.binary, "--baseline", args.baseline,
               "--json", report]
    done = check.run(command, shown=["python3", "scripts/bench.py", *command[2:]])
    require(report.is_file(),
            f"bench.py exit code {done.returncode}: {tail(done.stderr)}")
    data = json.loads(report.read_text(encoding="utf-8"))
    rows = {(row["scene"], row["threads"], row["build"]): row for row in data["results"]}
    cases = sorted({key[:2] for key in rows})
    measured, ratios = [], []
    for scene, threads in cases:
        old = rows[scene, threads, "baseline"]["median_cpu_ms"]
        new = rows[scene, threads, "current"]["median_cpu_ms"]
        require(old > 0, f"{scene}: the baseline used no measurable CPU time")
        ratios.append(new / old)
        measured.append(f"{scene}, {threads} threads: median CPU {old} -> {new} ms "
                        f"(ratio {new / old:.3f})")
    for scene, files in data["sha256"].items():
        measured += [f"reference {scene} {name}: {value}" for name, value in files.items()]
    if data["identical"]:
        measured.insert(0, "output: identical to the baseline")
    else:
        # bench.py compares every run with the first baseline run. A file that changed on
        # purpose differs in all current runs, one that varies between runs only in some.
        wrong = re.findall(r"MISMATCH (\S+) (\S+): current build", done.stderr)
        for scene, name in sorted(set(wrong)):
            runs = data["runs"] * sum(case[0] == scene for case in cases)
            require(wrong.count((scene, name)) == runs,
                    f"{scene} {name}: the current build does not repeat its own output")
        require("baseline build" not in done.stderr,
                "the baseline build does not repeat its own output")
        require(wrong, f"bench.py reported a mismatch: {tail(done.stderr)}")
        changed = ", ".join(f"{scene} {name}" for scene, name in sorted(set(wrong)))
        measured.insert(0, f"output: CHANGED from the baseline in {changed}. "
                           "Check that CHANGELOG.md says so.")
    require(max(ratios) <= CPU_RATIO_LIMIT,
            "; ".join([f"worst CPU ratio {max(ratios):.3f} is above {CPU_RATIO_LIMIT}",
                       *measured]))
    return measured


def check_dependencies(check, args):
    command = ["cargo", "tree", "--locked", "--target", "all", "--edges", "normal,build",
               "--prefix", "none"]
    try:
        done = check.run(command, cwd=ROOT)
    except FileNotFoundError:
        raise NotRun("cargo was not found")
    require(done.returncode == 0,
            f"exit code {done.returncode}: {tail(done.stderr)}")
    names = {line.split()[0] for line in done.stdout.splitlines() if line.strip()}
    require("symplect3d" in names, "cargo tree did not list symplect3d")
    found = sorted(name for name in names
                   if "cuda" in name.lower() or name in ("cust", "naga")
                   or name.startswith("wgpu"))
    require(not found, f"default dependencies include {', '.join(found)}")
    return [f"{len(names) - 1} external packages, none for CUDA or wgpu"]


def check_usage(check, args):
    cwd = check.directory("u01")
    for options in [["--help"], ["-h"], ["help"], ["render", "--help"], ["audio", "-h"]]:
        done = check.succeed([args.binary, *options], cwd=cwd)
        require("EXIT CODES" in done.stdout, f"{' '.join(options)} printed no exit codes")
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    for flag in ["--version", "-V"]:
        done = check.succeed([args.binary, flag], cwd=cwd)
        require(done.stdout.strip() == f"symplect3d {version}",
                f"{flag} printed {done.stdout.strip()!r}, Cargo.toml has {version}")
    done = check.succeed([args.binary, "list-scenes"], cwd=cwd)
    require(all(scene in done.stdout for scene in SCENES), "list-scenes misses a scene")
    require(not any(cwd.iterdir()), "a help or version command wrote a file")
    return [f"help, version {version} and scene list: exit 0, no files"]


INVALID = [
    ["render", "--width", "0"],
    ["render", "--width"],
    ["render", "--scene", "bad"],
    ["render", "--pass", "bad"],
    ["render", "--unknown", "1"],
    ["render", "--pass", "timeline", "--frame", "900"],
    ["audio", "--duration", "0"],
    ["audio", "--duration", "NaN"],
    ["info", "--unknown"],
    ["unknown"],
]


def check_invalid(check, args):
    for number, options in enumerate(INVALID):
        cwd = check.directory(f"u02/{number}")
        done = check.run([args.binary, *options], cwd=cwd)
        name = " ".join(options)
        require(done.returncode == 2, f"{name}: exit code {done.returncode}, expected 2")
        require(done.stderr.startswith("symplect3d: ")
                and len(done.stderr.split()) > 1, f"{name}: no reason on stderr")
        require(not any(cwd.iterdir()), f"{name}: files were written")
    return [f"{len(INVALID)} invalid commands: exit 2 with a reason, no files"]


def check_unwritable(check, args):
    cwd = check.directory("u03")
    # A file where a directory must be fails on every system, also for an administrator.
    (cwd / "blocker").write_text("keep")
    (cwd / "out" / "beauty_0000.png").mkdir(parents=True)
    size = ["--width", "8", "--height", "4"]
    cases = [
        ["render", *size, "--out", "blocker"],
        ["render", *size, "--out", "out", "--qa-json", "report.json"],
        ["audio", "--duration", "0.01", "--out", "blocker/a.wav"],
    ]
    for options in cases:
        done = check.run([args.binary, *options], cwd=cwd)
        name = " ".join(options)
        require(done.returncode == 1, f"{name}: exit code {done.returncode}, expected 1")
        require(done.stderr.startswith("symplect3d: "), f"{name}: no reason on stderr")
        require("Rendered" not in done.stdout and "Synthesized" not in done.stdout,
                f"{name}: reported success")
        require(not (cwd / "report.json").exists(), f"{name}: published a QA report")
    require((cwd / "blocker").read_text() == "keep", "the blocking file was changed")
    return [f"{len(cases)} unwritable destinations: exit 1, no success line or QA report"]


def output_of(command):
    try:
        done = subprocess.run(command, capture_output=True, text=True, errors="replace",
                              cwd=ROOT, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return None
    return done.stdout.strip() if done.returncode == 0 else None


def cpu_name():
    if sys.platform == "darwin":
        return output_of(["sysctl", "-n", "machdep.cpu.brand_string"])
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or None


def environment(args):
    status = output_of(["git", "status", "--porcelain"])
    rustc = output_of(["rustc", "-vV"]) or ""
    host = re.search(r"^host: (.+)$", rustc, re.M)
    lock = ROOT / "Cargo.lock"
    info = {
        "version": output_of([str(args.binary), "--version"]),
        # The commit of the source tree. It does not prove how the binary was built.
        "checkout commit": output_of(["git", "rev-parse", "HEAD"]),
        "working tree changed": None if status is None else ("yes" if status else "no"),
        "Cargo.lock SHA-256": digest(lock) if lock.is_file() else None,
        "binary SHA-256": digest(args.binary),
        "rustc": rustc.splitlines()[0] if rustc else None,
        "target": host[1] if host else None,
        "system": f"{platform.system()} {platform.release()} {platform.machine()}",
        "CPU": cpu_name(),
        "logical cores": os.cpu_count(),
        "render threads": os.environ.get("RAYON_NUM_THREADS") or os.cpu_count(),
        "R02 thread counts": ", ".join(map(str, args.thread_counts)),
        "date": datetime.date.today().isoformat(),
    }
    if args.baseline:
        version = output_of([str(args.baseline), "--version"])
        found = re.fullmatch(r"symplect3d (\S+)", version or "")
        tag = f"v{found[1]}" if found else None
        commit = tag and output_of(["git", "rev-parse", "--verify", f"{tag}^{{commit}}"])
        info["baseline version"] = version
        # The tag is inferred from the version. It does not prove how the file was built.
        info["baseline tag"] = f"{tag} ({commit})" if commit else None
        info["baseline SHA-256"] = digest(args.baseline)
    return {key: "unknown" if value is None else value for key, value in info.items()}


def checks():
    hashes = {}  # R02 leaves them for R04.
    return [
        ("Q01", "required", "Both scenes: QA pass, 0 px parity mismatch, Clay chroma 0, "
         "and the four timeline cuts take one frame", check_passes),
        ("R02", "required", "Both PNGs and the QA JSON have the same SHA-256 at 1, 2 and "
         "all threads", lambda check, args: check_threads(check, args, hashes)),
        ("R04", "informational", "SHA-256 of the six output files of R02, to compare across systems",
         lambda check, args: check_hashes(hashes)),
        ("R05", "required", "Repeated WAV files of 3 s and 30 s have the same SHA-256",
         check_audio),
        ("P02", "budget", "Peak resident memory of a 3840x2160 Beauty and Clay pair is below "
         f"{RSS_LIMIT} bytes", check_memory),
        ("P03", "budget", "Median CPU time is at most "
         f"{CPU_RATIO_LIMIT:.2f} times the baseline. Changed output is recorded",
         check_baseline),
        ("C01", "required", "The default dependency tree has no CUDA or wgpu",
         check_dependencies),
        ("U01", "required", "Help, version and scene list exit 0", check_usage),
        ("U02", "required", "Invalid arguments exit 2 with a reason and write no file",
         check_invalid),
        ("U03/L01", "required", "Unwritable destinations exit 1 and report no success",
         check_unwritable),
    ]


def run_checks(args, work):
    paths = [(work, "$WORK"), (ROOT, "."), (Path(sys.executable), "python3")]
    for path, label in [(args.binary, "$BINARY"), (args.baseline, "$BASELINE")]:
        # A build inside the repository has a path that means the same everywhere.
        if path and ROOT not in path.parents:
            paths.append((path, label))
    redact = Redactor(paths)
    results = []
    for name, kind, expected, function in checks():
        check = Check(redact, work)
        try:
            verdict, measured = "pass", function(check, args)
        except NotRun as reason:
            verdict, measured = "not run", [str(reason)]
        except Failed as reason:
            verdict, measured = "fail", [str(reason)]
        except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
            verdict, measured = "fail", [f"{type(error).__name__}: {error}"]
        results.append({"id": name, "kind": kind, "verdict": verdict, "expected": expected,
                        "measured": [" ".join(redact(line).split()) for line in measured],
                        "commands": check.commands})
        print(f"{name:<8} {kind:<13} {verdict}", flush=True)
        if verdict == "fail":
            print(f"         {redact(measured[0])}", file=sys.stderr)
    info = {key: redact(value) if isinstance(value, str) else value
            for key, value in environment(args).items()}
    return info, results


def markdown(info, results):
    lines = ["# symplect3d release check", ""]
    lines += [f"- {key}: {value}" for key, value in info.items()]
    lines += ["", "| ID | Kind | Verdict | Expected |", "| --- | --- | --- | --- |"]
    lines += [f"| {r['id']} | {r['kind']} | {r['verdict']} | {r['expected']} |"
              for r in results]
    lines += ["", "These are local checks of one host. They do not qualify a release."]
    lines += ["", "`$BINARY` is the checked build, `$BASELINE` the older one and `$WORK` an "
              "empty scratch directory.", "U01 to U03 run inside an empty directory. U03 first "
              "makes a file `blocker` and a directory `out/beauty_0000.png` there."]
    for r in results:
        lines += ["", f"## {r['id']}: {r['verdict']}", ""]
        lines += [f"- {line}" for line in r["measured"]]
        if r["commands"]:
            lines += ["", "```bash", *r["commands"], "```"]
    return "\n".join(lines) + "\n"


# Everything below up to main() belongs to --release-gate. It reads evidence and runs no build.
LOCAL_BUILD = "target/release/symplect3d"
BASELINE_SAME = "output: identical to the baseline"
# The job names of .github/workflows. The macOS job runs on main only.
CI_JOBS = ("Rust 1.85.0 / Linux", "Rust stable / Linux", "Rust stable / Windows",
           "Python scripts / Linux", "GPU on lavapipe / Linux", "Rust stable / macOS")
MAIN_ONLY_JOBS = ("Rust stable / macOS",)
# What a script cannot verify, as named results in <gate>.json.
ATTESTED = {
    "Q03": ("saved_states", "primary_ray_count", "reverse_order", "resume"),
    "COMP01": ("public_api", "v030_consumer", "json_contract", "tag_audio"),
    "LIC01": ("source_provenance", "license_texts", "dependency_licenses", "consent",
              "credits_three_languages"),
    "PKG01": ("inventory", "examples_from_package"),
    "REV01": ("independent_review", "human_approval", "mutation_evidence"),
    "MAN01": ("gpu_tests", "visual_review", "cargo_audit", "secret_scan"),
}
# The least a reviewed input set holds for each built-in scene, at tick 0. Each kind maps to
# the line of record.json that must name the same digest.
BUILTIN_KINDS = {"beauty": "{} beauty_0000.png", "clay": "{} clay_0000.png",
                 "qa": "{} qa.json", "wav_3s": "{} 3 s, 3 runs",
                 "wav_30s": "{} 30 s, 3 runs"}
GATE_THREADS = (1, 2, 4)
# The files of each scene that bench.py hashes for its reference and that R04 lists.
REFERENCE_FILES = ("beauty_0000.png", "clay_0000.png", "qa.json")
EXTRA_FIELDS = {"PKG01": ("packages",),
                "REV01": ("input_set_sha256", "pr_head", "tested_merge", "jobs")}
HOST_FILES = ("artifacts.json", "build.json", "record.json")
# The fields of the environment in record.json that the gate reads.
ENVIRONMENT_READ = ("checkout commit", "working tree changed", "Cargo.lock SHA-256", "target",
                    "binary SHA-256", "version", "baseline SHA-256", "baseline version",
                    "baseline tag", "rustc", "system")
GATE_OUTPUTS = ("gate.json", "gate.md")


class Evidence:
    """The evidence directory and the candidate that it has to describe."""

    def __init__(self, directory, tool):
        self.tool = tool  # compare_artifacts
        self.directory = directory
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.version = re.search(r'^version = "([^"]+)"', manifest, re.M)[1]
        self.msrv = re.search(r'^rust-version = "([^"]+)"', manifest, re.M)[1]
        declared = re.search(r"^\[features\]\n(.*?)(?=^\[|\Z)", manifest, re.M | re.S)
        self.features = [name for name in
                         re.findall(r"^([\w-]+)\s*=", declared[1] if declared else "", re.M)
                         if name != "default"]
        self.commit = output_of(["git", "rev-parse", "HEAD"])
        self.changed = output_of(["git", "status", "--porcelain"])
        self.lock = digest(ROOT / "Cargo.lock")
        self.loaded = None

    def check_commit(self, commit, lock, label):
        require(self.commit is not None, "the commit of the checkout is unknown")
        require(commit == self.commit, f"{label}: stale, made for another commit")
        require(lock == self.lock, f"{label}: made with another Cargo.lock")

    def unsafe_entry(self):
        """The first symlink or special file below the directory. Opening one could leave
        the directory or wait forever for a writer."""
        pending = [self.directory]
        while pending:
            with os.scandir(pending.pop()) as entries:
                for entry in sorted(entries, key=lambda item: item.name):
                    if entry.is_dir(follow_symlinks=False):
                        pending.append(entry.path)
                    elif not entry.is_file(follow_symlinks=False):
                        return Path(entry.path).relative_to(self.directory)
        return None

    def file(self, name):
        path = self.directory / name
        if path.is_file():
            return path
        require(not os.path.lexists(path), f"{name} is not a regular file")
        raise NotRun(f"missing evidence file {name}")

    def load(self, name):
        return self.tool.load_json(self.file(name).read_bytes())

    def host_directories(self):
        root = self.directory / "hosts"
        return sorted(p for p in root.iterdir() if p.is_dir()) if root.is_dir() else []

    def check_schemas(self):
        """Raise SchemaError for a malformed file, also where a verdict would hide it."""
        readers = [self.inputs]
        readers += [partial(self.attestation_file, gate) for gate in ATTESTED]
        readers += [partial(self.host_file, directory, name)
                    for directory in self.host_directories() for name in HOST_FILES]
        for read in readers:
            try:
                read()
            except (NotRun, Failed, self.tool.GateFailure, OSError):
                pass  # judge() reports it.

    def text(self, value, name, pattern=None):
        if pattern:
            self.tool.check_string(value, pattern, name)
        elif not isinstance(value, str):
            raise self.tool.SchemaError(f"invalid {name}")

    def version_one(self, data):
        if type(data["schema_version"]) is not int or data["schema_version"] != 1:
            raise self.tool.SchemaError("unsupported schema version")

    def hosts(self):
        """Every directory below hosts/ with its manifest, build record and local record."""
        if self.loaded is None:
            found = self.host_directories()
            if not found:
                raise NotRun("no host evidence below hosts/")
            loaded = []
            for directory in found:
                manifest, build, record = (self.host_file(directory, name)
                                           for name in HOST_FILES)
                loaded.append({"name": directory.name, "directory": directory,
                               "manifest": manifest, "build": build, "record": record,
                               "rows": self.tool.validate(manifest)})
            self.loaded = loaded
        return self.loaded

    def host_file(self, directory, name):
        """Read one file of a host and check its schema."""
        self.tool.public_id(directory.name)
        data = self.load(f"hosts/{directory.name}/{name}")
        if name == "build.json":
            self.check_build(data)
        elif name == "record.json":
            self.check_record(data)
        else:
            self.tool.validate(data)
        return data

    def check_build(self, build):
        self.tool.fields(build, ("schema_version", "commit", "cargo_lock_sha256", "rustc",
                                 "target", "features", "rustflags", "build_job",
                                 "binary_sha256", "baseline_sha256", "version"))
        self.version_one(build)
        self.text(build["commit"], "commit", self.tool.COMMIT)
        for name in ("cargo_lock_sha256", "binary_sha256", "baseline_sha256"):
            self.text(build[name], name, self.tool.SHA256)
        for name in ("rustc", "target", "build_job"):
            self.tool.public_id(build[name])
        for name in ("rustflags", "version"):
            self.text(build[name], name)
        if not isinstance(build["features"], list):
            raise self.tool.SchemaError("expected a features list")
        for feature in build["features"]:
            self.tool.public_id(feature)

    def check_record(self, record):
        # IDs, kinds and verdicts are copied into the summary. Only the IDs of this checkout
        # pass, so that no other word, such as an account name, can take their place.
        known = "|".join(re.escape(name) for name, *_ in checks())
        forms = {"id": known, "kind": "required|informational|budget",
                 "verdict": "pass|fail|not run"}
        ok = (isinstance(record, dict) and isinstance(record.get("environment"), dict)
              and all(isinstance(record["environment"].get(key, ""), str)
                      for key in ENVIRONMENT_READ)
              and isinstance(record.get("checks"), list)
              and all(isinstance(c, dict) and isinstance(c.get("measured"), list)
                      and all(isinstance(line, str) for line in c["measured"])
                      and all(isinstance(c.get(k), str) and re.fullmatch(form, c[k])
                              for k, form in forms.items())
                      for c in record["checks"]))
        # A repeated ID could hide a failed check behind a passing one.
        if (not ok or type(record.get("required_passed")) is not bool
                or len({c["id"] for c in record["checks"]}) != len(record["checks"])):
            raise self.tool.SchemaError("record.json does not follow the local record schema")

    def inputs(self):
        path = self.file("inputs.json")
        return (path, *self.tool.read_input_set(path))

    def required_items(self, gate):
        required = list(ATTESTED[gate])
        if gate == "COMP01":
            builds = ["default", *self.features] + (["all"] if len(self.features) > 1 else [])
            required += [f"{toolchain}_{build}" for toolchain in ("msrv", "stable")
                         for build in builds]
        return required

    def attestation_file(self, gate):
        """Read <gate>.json and check its schema, whatever its results are."""
        name = f"{gate.lower()}.json"
        data = self.load(name)
        self.tool.fields(data, ("schema_version", "id", "commit", "cargo_lock_sha256",
                                "items", *EXTRA_FIELDS.get(gate, ())))
        self.version_one(data)
        self.text(data["commit"], "commit", self.tool.COMMIT)
        self.text(data["cargo_lock_sha256"], "cargo_lock_sha256", self.tool.SHA256)
        if data["id"] != gate:
            raise self.tool.SchemaError("evidence id does not match its file name")
        items = data["items"]
        if (not isinstance(items, dict) or set(items) - set(self.required_items(gate))
                or any(value not in ("pass", "fail", "not run") for value in items.values())):
            raise self.tool.SchemaError(f"invalid items in {name}")
        if gate == "PKG01":
            self.check_packages(data["packages"])
        if gate == "REV01":
            self.check_review(data)
        return data

    def check_packages(self, packages):
        if not isinstance(packages, dict):
            raise self.tool.SchemaError("expected a packages object")
        for name, value in packages.items():
            self.tool.public_id(name)
            self.text(value, "package SHA-256", self.tool.SHA256)

    def check_review(self, data):
        self.text(data["input_set_sha256"], "input_set_sha256", self.tool.SHA256)
        for name in ("pr_head", "tested_merge"):
            self.text(data[name], name, self.tool.COMMIT)
        jobs = data["jobs"]
        if not isinstance(jobs, dict) or set(jobs) - set(CI_JOBS):
            raise self.tool.SchemaError("invalid jobs in rev01.json")
        for job in jobs.values():
            self.tool.fields(job, ("result", "commit", "run_id"))
            if (job["result"] not in ("pass", "fail", "not run")
                    or type(job["run_id"]) is not int or job["run_id"] <= 0):
                raise self.tool.SchemaError("invalid CI job")
            self.text(job["commit"], "job commit", self.tool.COMMIT)

    def attestation(self, gate):
        """Read <gate>.json and require a pass for every item of the gate."""
        name = f"{gate.lower()}.json"
        data = self.attestation_file(gate)
        self.check_commit(data["commit"], data["cargo_lock_sha256"], name)
        required, items = self.required_items(gate), data["items"]
        failed = [item for item in required if items.get(item) == "fail"]
        require(not failed, f"{name}: failed: {', '.join(failed)}")
        missing = [item for item in required if items.get(item) != "pass"]
        if missing:
            raise NotRun(f"{name}: not run: {', '.join(missing)}")
        return data


def gate_sources(evidence):
    require(evidence.changed == "", "the checkout has changes or git cannot read it")
    required = [name for name, kind, *_ in checks() if kind == "required"]
    hosts = evidence.hosts()
    require(len({host["build"]["binary_sha256"] for host in hosts}) == len(hosts),
            "two hosts record the same binary")
    for host in hosts:
        name, build, manifest = host["name"], host["build"], host["manifest"]
        evidence.check_commit(build["commit"], build["cargo_lock_sha256"], f"{name} build")
        require(build["version"] == f"symplect3d {evidence.version}",
                f"{name}: stale binary, its version is not {evidence.version}")
        require(build["rustflags"] == "",
                f"{name}: built with extra rustflags, such as native CPU or PGO")
        # The released build. A gate for output behind a feature has to be added here.
        require(build["features"] == [] and manifest["features"] == [],
                f"{name}: not a build with default features")
        require(build["target"] == manifest["target"]
                and build["rustc"] == manifest["rustc"]["release"],
                f"{name}: the build record and artifacts.json disagree")
        environment = host["record"]["environment"]
        wanted = {"checkout commit": evidence.commit, "working tree changed": "no",
                  "Cargo.lock SHA-256": evidence.lock, "target": build["target"],
                  "binary SHA-256": build["binary_sha256"], "version": build["version"],
                  "baseline SHA-256": build["baseline_sha256"]}
        wrong = [key for key, value in wanted.items() if environment.get(key) != value]
        require(not wrong, f"{name}: record.json is stale or mismatched in {', '.join(wrong)}")
        require(str(environment.get("rustc")).startswith(f"rustc {build['rustc']} "),
                f"{name}: record.json used another toolchain")
        # platform.system() and platform.machine() of the host that wrote the record.
        system = str(environment.get("system")).split()
        machines = {"x86_64": ("x86_64", "AMD64"), "aarch64": ("aarch64", "arm64")}
        require(system[:1] == [{"linux": "Linux", "macos": "Darwin"}[manifest["os"]]]
                and system[-1] in machines[manifest["arch"]],
                f"{name}: record.json was written on another OS or CPU")
        verdicts = {c["id"]: c["verdict"] for c in host["record"]["checks"]}
        needed = set(required) | {c["id"] for c in host["record"]["checks"]
                                  if c["kind"] == "required"}
        failed = sorted(item for item in needed if verdicts.get(item) == "fail")
        require(not failed, f"{name}: failed local checks: {', '.join(failed)}")
        missing = sorted(item for item in needed if verdicts.get(item) != "pass")
        if missing:
            raise NotRun(f"{name}: local checks not run: {', '.join(missing)}")
        require(host["record"]["required_passed"] is True,
                f"{name}: record.json says that the required checks did not pass")


def measured_by(host, item):
    """The measured lines of a local check. They mean something only if it passed."""
    found = next((c for c in host["record"]["checks"] if c["id"] == item), None)
    verdict = found["verdict"] if found else "not run"
    require(verdict != "fail", f"{host['name']}: {item} did not pass in record.json")
    if verdict != "pass":
        raise NotRun(f"{host['name']}: {item} is not run in record.json")
    return found["measured"]


# A P03 that failed on the CPU ratio alone: check_baseline() joins the ratio and its lines
# with "; " into one.
SLOW_P03 = re.compile(r"worst CPU ratio \d+\.\d+ is above \d+\.\d+; ")


def compared_output(host):
    """The lines of P03. Its CPU time is a budget, so a P03 that failed on that alone has
    still compared the output."""
    for check in host["record"]["checks"]:
        if check["id"] == "P03" and check["verdict"] == "fail" and len(check["measured"]) == 1:
            slow = SLOW_P03.match(check["measured"][0])
            if slow:
                return check["measured"][0][slow.end():].split("; ")
    return measured_by(host, "P03")


def digests(lines, prefix=""):
    """The `name: digest` lines of a check that start with prefix, one digest for each name."""
    found = {}
    for line in lines:
        if line.startswith(prefix) and ": " in line:
            name, value = line[len(prefix):].rsplit(": ", 1)
            require(found.setdefault(name, value) == value,
                    "record.json names two digests for one file")
    return found


def numbers(version):
    return tuple(int(part) for part in re.match(r"(\d+)\.(\d+)\.(\d+)", version).groups())


def previous_release(version):
    """The newest release tag below version among those that the candidate contains."""
    tags = (output_of(["git", "tag", "--merged", "HEAD", "--list", "v*"]) or "").split()
    older = [tag for tag in tags if re.fullmatch(r"v\d+\.\d+\.\d+", tag)
             and numbers(tag[1:]) < numbers(version)]
    return max(older, key=lambda tag: numbers(tag[1:]), default=None)


def check_coverage(inputs):
    for scene in SCENES:
        for kind in BUILTIN_KINDS:
            for threads in GATE_THREADS:
                repeats = [key for key in inputs
                           if key[:3] == (scene, 0, threads) and key[4] == kind]
                require(len(repeats) >= 2, f"inputs.json needs two repeats of case={scene} "
                        f"tick=0 threads={threads} kind={kind}")


def gate_cross_host(evidence):
    path, _, inputs = evidence.inputs()
    check_coverage(inputs)
    groups = {}
    for host in evidence.hosts():
        name, manifest = host["name"], host["manifest"]
        evidence.check_commit(manifest["commit"], manifest["cargo_lock_sha256"], name)
        actual = evidence.tool.index_artifacts(evidence.tool.hash_artifacts(
            host["directory"], inputs)[0])
        require(actual == host["rows"], f"{name}: files differ from artifacts.json")
        same = {}
        for (case, tick, _, _, kind), row in actual.items():
            first = same.setdefault((case, tick, kind), row["sha256"])
            require(row["sha256"] == first, f"{name}: case={case} tick={tick} kind={kind} "
                    "differs between threads or repeats")
        # The manifest must come from the binary that record.json checked.
        recorded = digests(measured_by(host, "R04") + measured_by(host, "R05"))
        for scene in SCENES:
            for kind, label in BUILTIN_KINDS.items():
                require(recorded.get(label.format(scene)) == same[scene, 0, kind],
                        f"{name}: {scene} {kind} is not the output that record.json measured")
        groups.setdefault(manifest["rustc"]["release"], []).append(manifest)
    msrv = f"{evidence.msrv}.0"  # The release that Checks pins.
    stable = [release for release in groups
              if re.fullmatch(r"\d+\.\d+\.\d+", release)
              and numbers(release)[:2] > numbers(msrv)[:2]]
    require(set(groups) <= {msrv, *stable}, f"a run used neither Rust {msrv} nor a newer stable")
    require(msrv in groups and stable, f"need runs of both Rust {msrv} and a newer stable")
    reference = None
    for release, manifests in sorted(groups.items()):
        try:
            evidence.tool.compare(manifests, path)
        except evidence.tool.GateFailure as error:
            raise Failed(f"Rust {release}: {error}")
        # compare() covers the hosts of one toolchain. This covers one toolchain to another.
        first = manifests[0]
        found = (sorted(first["features"]), evidence.tool.validate(first))
        reference = reference or found
        require(found == reference, f"Rust {release}: features or digests differ from "
                "the other toolchain")


def gate_visual(evidence):
    evidence.attestation("Q03")
    _, _, inputs = evidence.inputs()
    for host in evidence.hosts():
        _, paths = evidence.tool.hash_artifacts(host["directory"], inputs)
        for key, path in paths.items():
            if key[4] == "qa":
                try:
                    read_qa(path)
                except (ValueError, KeyError, TypeError):
                    raise Failed(f"{host['name']}: unreadable QA report of case={key[0]}")
                except Failed:
                    raise Failed(f"{host['name']}: QA did not pass for case={key[0]}")


def gate_compat(evidence):
    evidence.attestation("COMP01")
    for host in evidence.hosts():
        name, environment = host["name"], host["record"]["environment"]
        # A changed output is named as such, whatever the CPU budget of P03 says.
        require(not any("output: CHANGED" in line for c in host["record"]["checks"]
                        if c["id"] == "P03" for line in c["measured"]),
                f"{name}: output changed from the baseline")
        measured = compared_output(host)
        if BASELINE_SAME not in measured:
            raise NotRun(f"{name}: record.json has no baseline comparison (--baseline)")
        # The reference digests are those of the baseline, R04 lists those of the candidate.
        reference = digests(measured, "reference ")
        current = digests(measured_by(host, "R04"))
        differ = [key for scene in SCENES for key in
                  (f"{scene} {file}" for file in REFERENCE_FILES)
                  if key not in reference or reference[key] != current.get(key)]
        require(not differ, f"{name}: the P03 reference digests are not those of R04 for "
                f"{', '.join(differ)}")
        tag = previous_release(evidence.version)
        commit = tag and output_of(["git", "rev-parse", "--verify", f"{tag}^{{commit}}"])
        require(commit and environment.get("baseline tag") == f"{tag} ({commit})",
                f"{name}: the baseline is not the previous release tag of this checkout")
        require(environment.get("baseline version") == f"symplect3d {tag[1:]}",
                f"{name}: the baseline binary does not report version {tag[1:]}")


def gate_license(evidence):
    done = subprocess.run([sys.executable, str(ROOT / "scripts" / "check_provenance.py"),
                           "--check"], capture_output=True, text=True, errors="replace",
                          cwd=ROOT, timeout=TIMEOUT)
    # Its message can name any path, so it is not copied into the summary.
    require(done.returncode == 0,
            f"check_provenance.py --check failed with exit code {done.returncode}, "
            "run it to see why")
    evidence.attestation("LIC01")


def gate_package(evidence):
    packages = evidence.attestation("PKG01")["packages"]
    crate = f"symplect3d-{evidence.version}.crate"
    require(crate in packages and any(name.endswith(".zip") for name in packages),
            f"pkg01.json needs {crate} and a .zip")
    root = evidence.directory / "packages"
    present = {p.name for p in root.iterdir()} if root.is_dir() else set()
    require(present == set(packages), "packages/ and pkg01.json list different files")
    for name, value in packages.items():
        require((root / name).is_file(), f"package {name} is not a regular file")
        require(digest(root / name) == value, f"package {name} differs from pkg01.json")


def gate_review(evidence):
    data = evidence.attestation("REV01")
    _, input_hash, _ = evidence.inputs()
    require(data["input_set_sha256"] == input_hash, "rev01.json reviewed another inputs.json")
    # The candidate is the PR head itself or the commit that merged it.
    line = (output_of(["git", "rev-list", "--parents", "-n", "1", "HEAD"]) or "").split()
    require(data["pr_head"] in line[:1] + line[2:],
            "the PR head is not what the candidate merged")
    jobs = data["jobs"]
    for name in CI_JOBS:
        if name not in jobs:
            raise NotRun(f"CI job {name} is not recorded")
        job = jobs[name]
        require(job["result"] != "fail", f"CI job {name} failed")
        if job["result"] != "pass":
            raise NotRun(f"CI job {name} did not run")
        allowed = {evidence.commit}
        if name not in MAIN_ONLY_JOBS:
            allowed.add(data["tested_merge"])
        require(job["commit"] in allowed, f"CI job {name} tested another commit")


def gates():
    return [
        ("SRC01", "Each host: a locked build of this clean checkout, the checked binary and "
         "all required local checks", gate_sources),
        ("R04/R06", "Linux x86_64 and macOS aarch64, Rust MSRV and stable: the reviewed file "
         "set has the same bytes everywhere", gate_cross_host),
        ("Q03", "Every QA report passes. Saved states, ray count, order and resume are "
         "recorded", gate_visual),
        ("COMP01", "P03 finds the output of the previous release, and the API and tests are "
         "recorded", gate_compat),
        ("LIC01", "Provenance check passes and the license review is recorded", gate_license),
        ("PKG01", "The .crate and .zip match their recorded digests and review", gate_package),
        ("REV01", "Six CI jobs, independent review and human approval for this candidate",
         gate_review),
        ("MAN01", "GPU tests, visual review, dependency audit and secret scan",
         lambda evidence: evidence.attestation("MAN01")),
    ]


def judge(evidence):
    results = []
    for name, expected, function in gates():
        verdict, reason = "pass", ""
        try:
            function(evidence)
        except NotRun as error:
            verdict, reason = "not run", str(error)
        except (Failed, evidence.tool.GateFailure) as error:
            verdict, reason = "fail", str(error)
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
            # The message of these errors can hold a private path.
            verdict, reason = "fail", f"could not read evidence ({type(error).__name__})"
        results.append({"id": name, "verdict": verdict, "expected": expected,
                        "reason": reason})
    return results


def gate_markdown(summary):
    lines = ["# symplect3d release gate", "",
             f"- release ready: {str(summary['release_ready']).lower()}"]
    lines += [f"- {key}: {value}" for key, value in summary["candidate"].items()]
    lines += ["", "| ID | Verdict | Expected | Reason |", "| --- | --- | --- | --- |"]
    lines += [f"| {g['id']} | {g['verdict']} | {g['expected']} | {g['reason']} |"
              for g in summary["gates"]]
    lines += ["", "A failed budget does not change the verdict. Explain it in the release notes. "
              "COMP01 still needs the output comparison of P03.", ""]
    lines += [f"- {b['host']} {b['id']}: {b['verdict']}" for b in summary["budgets"]]
    return "\n".join(lines) + "\n"


def lies_below(path, directory):
    """Whether path, which holds no symlink, is directory or lies below it."""
    # samefile, not text: a file system can ignore case.
    return any(os.path.exists(step) and os.path.samefile(step, directory)
               for step in [path, *path.parents])


def unsafe_output(out, evidence_dir):
    """Whether --out is a symlink, or leads through a symlink that lies in the evidence,
    directly or by way of other links. Removing or writing a summary there could change files
    elsewhere."""
    path = Path.cwd() / out  # Keeps "..", which leads elsewhere after a symlink.
    if os.path.islink(path):
        return True
    # Without the evidence directory no link lies in it, and one above the output is the
    # user's own, such as /tmp on macOS.
    if evidence_dir is None or not os.path.isdir(evidence_dir):
        return False
    real, parts, followed = Path(), list(path.parts), 0
    while parts:
        part = parts.pop(0)
        if part == "..":
            real = real.parent
        elif not os.path.islink(real / part):
            real = real / part  # An absolute target starts over here, at its root.
        elif followed == 40 or lies_below(real, evidence_dir):  # 40: the links form a loop.
            return True
        else:
            followed += 1
            parts[:0] = Path(os.readlink(real / part)).parts
    return False


def discard_summary(directory):
    """Remove the summary of an earlier run. What cannot be removed is reported later."""
    for name in GATE_OUTPUTS if directory else ():
        try:
            (directory / name).unlink()
        except OSError:
            pass


def write_summary(out, summary):
    """Write both files or neither. gate.json comes last, so it never stands alone."""
    texts = {"gate.md": gate_markdown(summary),
             "gate.json": json.dumps(summary, indent=2) + "\n"}
    written = {}
    try:
        for name, text in texts.items():
            path = out / f".{name}.{os.getpid()}.tmp"
            with path.open("x", encoding="utf-8") as file:
                written[name] = path
                file.write(text)
        for name, path in written.items():
            os.replace(path, out / name)
    except BaseException:
        for path in written.values():
            path.unlink(missing_ok=True)
        discard_summary(out)
        raise


def evidence_results(evidence):
    """Judge every gate, unless the directory holds something that must not be opened."""
    try:
        unsafe = evidence.unsafe_entry()
    except OSError as error:
        reason = f"could not read evidence ({type(error).__name__})"
    else:
        if unsafe is None:
            evidence.check_schemas()
            return judge(evidence)
        try:
            for part in unsafe.parts:
                evidence.tool.public_id(part)
            shown = unsafe.as_posix()
        except evidence.tool.SchemaError:
            shown = "an entry"  # Its name is not fit for the summary.
        reason = f"the evidence holds a symlink or special file: {shown}"
    return [{"id": name, "verdict": "fail", "expected": expected, "reason": reason}
            for name, expected, _ in gates()]


def release_gate(parser, args):
    # Imported here, so that the local checks do not depend on it.
    import compare_artifacts
    out = args.out or args.evidence_dir
    # resolve() raises RuntimeError on a symlink loop before Python 3.13.
    try:
        directory = args.evidence_dir.resolve()
        require(directory.is_dir(), "")
    except (OSError, RuntimeError, Failed):
        parser.error("--evidence-dir: not a directory")
    try:
        out.mkdir(parents=True, exist_ok=True)
        redact = Redactor([(directory, "$EVIDENCE"), (out.resolve(), "$OUT"), (ROOT, ".")])
    except (OSError, RuntimeError) as error:
        parser.error(f"--out: could not use it ({type(error).__name__})")
    # main() removed them. One that is still there would outlive or block this run.
    if any(os.path.lexists(out / name) for name in GATE_OUTPUTS):
        parser.error("--out: gate.json or gate.md is a directory or cannot be replaced")
    try:
        evidence = Evidence(directory, compare_artifacts)
        results = evidence_results(evidence)
    except compare_artifacts.SchemaError as error:
        parser.error(redact(f"evidence schema: {error}"))
    except OSError as error:
        print(f"release_check: could not read the checkout ({type(error).__name__})",
              file=sys.stderr)
        return 1
    for result in results:
        result["reason"] = " ".join(redact(result["reason"]).split()).replace("|", "/")
        print(f"{result['id']:<8} {result['verdict']}", flush=True)
        if result["reason"]:
            print(f"         {result['reason']}", file=sys.stderr)
    ready = all(r["verdict"] == "pass" for r in results)
    budgets = [{"host": redact(host["name"]), "id": c["id"], "verdict": c["verdict"]}
               for host in evidence.loaded or [] for c in host["record"]["checks"]
               if c["kind"] == "budget"]
    summary = {"schema_version": 1, "release_ready": ready,
               "candidate": {"commit": evidence.commit or "unknown",
                             "cargo_lock_sha256": evidence.lock,
                             "version": redact(evidence.version)},
               "gates": results, "budgets": budgets}
    try:
        write_summary(out, summary)
    except OSError as error:
        print(f"release_check: could not write the summary ({type(error).__name__})",
              file=sys.stderr)
        return 1
    print(f"release ready: {str(ready).lower()}")
    return 0 if ready else 1


def gate_paths(argv):
    """--evidence-dir and --out of a gate run, or None for another run. argparse stops at the
    first bad argument, and a rejected run still has an earlier summary to remove."""
    found = {}
    for index, token in enumerate(argv):
        if token == "--":
            break
        typed, assigned, value = token.partition("=")
        for name in ["--release-gate", "--evidence-dir", "--out"]:
            # argparse also takes the start of a name.
            if len(typed) > 2 and name.startswith(typed):
                if not assigned:
                    following = argv[index + 1:index + 2]
                    value = "".join(v for v in following if not v.startswith("-"))
                found[name] = value or found.get(name)
    if "--release-gate" not in found:
        return None
    return tuple(Path(found[name]) if found.get(name) else None
                 for name in ["--evidence-dir", "--out"])


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", type=Path, help=f"default: {LOCAL_BUILD}")
    parser.add_argument("--out", type=Path, help="directory for the record, required "
                        "without --release-gate")
    parser.add_argument("--baseline", type=Path, help="older build to compare against")
    parser.add_argument("--full", action="store_true", help="also measure memory at 4K")
    parser.add_argument("--release-gate", action="store_true",
                        help="judge the evidence of all hosts")
    parser.add_argument("--evidence-dir", type=Path, help="evidence for --release-gate")
    # No rejected run may leave an earlier pass, so a summary goes before any verdict.
    early = gate_paths(sys.argv[1:])
    try:
        args = parser.parse_args()
    except SystemExit as stop:
        if stop.code and early:  # --help is not a rejected run.
            evidence_dir, out = early
            if not (out and unsafe_output(out, evidence_dir)):
                discard_summary(out or evidence_dir)
        raise
    if args.release_gate:
        if args.out and unsafe_output(args.out, args.evidence_dir):
            parser.error("--out: it is a symlink or leads through one in the evidence, so "
                         "nothing was removed or written there")
        discard_summary(args.out or args.evidence_dir)
        if args.evidence_dir is None:
            parser.error("--release-gate needs --evidence-dir")
        if args.binary or args.baseline or args.full:
            parser.error("--release-gate takes no --binary, --baseline or --full")
        return release_gate(parser, args)
    if args.evidence_dir is not None:
        parser.error("--evidence-dir needs --release-gate")
    if args.out is None:
        parser.error("the following arguments are required: --out")
    args.binary = args.binary or Path(LOCAL_BUILD)
    for name in ["binary", "baseline"]:
        path = getattr(args, name)
        if path is None:
            continue
        if not os.access(path, os.X_OK) or path.is_dir():
            parser.error(f"--{name}: {path} is not an executable file")
        setattr(args, name, path.resolve())
    try:
        args.out.mkdir(parents=True, exist_ok=True)
    except OSError as error:
        parser.error(f"--out: {error}")
    args.thread_counts = sorted({1, 2, os.cpu_count() or 2})

    with tempfile.TemporaryDirectory(prefix="symplect3d-release-check-") as tmp:
        info, results = run_checks(args, Path(tmp).resolve())
    passed = all(r["verdict"] == "pass" for r in results if r["kind"] == "required")
    record = {"environment": info, "required_passed": passed, "checks": results}
    try:
        (args.out / "record.json").write_text(json.dumps(record, indent=2) + "\n",
                                              encoding="utf-8")
        (args.out / "record.md").write_text(markdown(info, results), encoding="utf-8")
    except OSError as error:
        print(f"release_check: could not write the record: {error}", file=sys.stderr)
        return 1
    print(f"required checks passed: {str(passed).lower()}")
    print("These are local checks of one host. Only --release-gate judges a release.")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
