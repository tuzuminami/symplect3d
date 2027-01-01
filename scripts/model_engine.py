"""Starts the engine of an arm of the modeling benchmark and measures it.

Both arms answer the same request in the same two ways: one process for each request, or
one process that stays open. Time and peak memory come from the operating system, not from
what an engine prints. See docs/modeling-benchmark.md for the contract.
"""

from dataclasses import dataclass, field
import json
import math
import os
from pathlib import Path
import queue
import shutil
import signal
import statistics
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
ARMS = ("symplect3d", "blender")
MODES = ("process", "resident")
ADAPTER = ROOT / "benchmarks/modeling/arms/blender_evidence.py"
SCENE_FILES = {"blender": "scene.py", "symplect3d": "scene.s3d"}
BLENDER = Path("/Applications/Blender.app/Contents/MacOS/Blender")
SANDBOX = Path("/usr/bin/sandbox-exec")
REQUEST_VERSION = CONTRACT_VERSION = 1
STATUS = {0: "ok", 1: "scene_error", 2: "invalid_request"}


class Unavailable(RuntimeError):
    """The arm cannot run here. Its values are not measured, which is not a failure."""


def measured(value, unit):
    return {"status": "measured", "value": value, "unit": unit}


def not_measured(reason):
    return {"status": "not_measured", "reason": reason}


def peak_bytes(usage):
    return usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)


class Child:
    """A process in its own group, so that nothing of it outlives a run."""

    def __init__(self, command, env, cwd, stdout, stdin=subprocess.DEVNULL, stderr=subprocess.STDOUT):
        self.process = subprocess.Popen([str(c) for c in command], env=env, cwd=cwd, stdin=stdin,
                                        stdout=stdout, stderr=stderr, start_new_session=True)
        self.code = self.usage = None
        self.waiter = threading.Thread(target=self._wait, daemon=True)
        self.waiter.start()

    def _wait(self):
        _, status, self.usage = os.wait4(self.process.pid, 0)
        self.code = self.process.returncode = os.waitstatus_to_exitcode(status)

    def wait(self, seconds):
        self.waiter.join(seconds)
        return not self.waiter.is_alive()

    def stop(self, number=signal.SIGKILL):
        try:
            os.killpg(self.process.pid, number)
        except (ProcessLookupError, PermissionError):
            pass

    def kill(self):
        self.stop()
        self.wait(10)


@dataclass
class Outcome:
    status: str  # ok, scene_error, invalid_request, crash or timeout
    seconds: float
    out: Path
    log: str
    first: bool  # The first request that this process answered, so its start is included.
    peak_bytes: int = None


def sandbox_profile(home, runs, own, program):
    """No network, no personal files, no other run, no other program, writes only below own."""
    def quoted(path):
        text = str(path)
        if '"' in text or "\\" in text:
            raise ValueError("unsupported character in a path")
        return f'"{text}"'
    return "\n".join([
        "(version 1)", "(allow default)", "(deny network*)",
        f"(deny file-read* (subpath {quoted(home)}) (subpath {quoted(runs)}) (subpath \"/Volumes\"))",
        "(deny file-write*)",
        f"(allow file-read* file-write* (subpath {quoted(own)}))",
        '(allow file-write* (subpath "/private/var/folders") (subpath "/dev"))',
        "(deny process-exec*)", f"(allow process-exec* (literal {quoted(program)}))"])


@dataclass
class Engine:
    """One arm. `own` is its private directory below `runs`, which holds every run."""
    arm: str
    mode: str
    own: Path
    runs: Path
    binary: Path = None
    sandboxed: bool = True
    child: Child = None
    lines: queue.Queue = None
    count: int = 0
    answered: int = 0  # By the open process.
    peaks: list = field(default_factory=list)

    def __post_init__(self):
        self.own.mkdir(parents=True, exist_ok=True)
        self.binary = Path(self.binary or BLENDER if self.arm == "blender" else self.binary or "")
        if not (self.binary.is_file() and os.access(self.binary, os.X_OK)):
            raise Unavailable(f"the {self.arm} program is not installed or was not given")
        if self.sandboxed and not SANDBOX.exists():
            raise Unavailable("sandbox-exec is missing, so the engine cannot be confined")
        self.program = self.binary
        if self.arm == "symplect3d":
            # A copy, because the sandbox hides the checkout.
            self.program = self.own / "symplect3d"
            shutil.copy2(self.binary, self.program)
            require_contract(self.program)
        else:
            shutil.copyfile(ADAPTER, self.own / "adapter.py")

    def command(self, *arguments):
        command = [self.program, "scene", *arguments]
        if self.arm == "blender":
            command = [self.program, "--background", "--factory-startup", "--offline-mode",
                       "--python-exit-code", "1", "--python", self.own / "adapter.py", "--", *arguments]
        if not self.sandboxed:
            return command
        profile = self.own / "profile.sb"
        profile.write_text(sandbox_profile(Path.home().resolve(), self.runs, self.own, self.program))
        return [SANDBOX, "-f", profile, *command]

    def env(self):
        home = self.own / "home"
        home.mkdir(exist_ok=True)
        return {"HOME": str(home), "TMPDIR": str(self.own), "PATH": "/usr/bin:/bin",
                "LANG": "en_US.UTF-8"}

    def evidence(self, scene, request, timeout):
        """Answer one request for a scene text. Every request gets a new directory."""
        self.count += 1
        folder = self.own / f"{self.count:04d}"
        folder.mkdir()
        path, asked, out = folder / SCENE_FILES[self.arm], folder / "request.json", folder / "out"
        path.write_text(scene, encoding="utf-8")
        asked.write_text(json.dumps(request), encoding="utf-8")
        run = self._resident if self.mode == "resident" else self._process
        status, seconds, first, peak, text = run(path, asked, out, timeout)
        log = out / "log.txt"
        if log.is_file() and not log.is_symlink():
            text = log.read_text(encoding="utf-8", errors="replace")
        return Outcome(status, seconds, out, text.replace(str(folder), "."), first, peak)

    def _process(self, scene, request, out, timeout):
        output = scene.parent / "output.txt"
        with output.open("wb") as stream:
            start = time.perf_counter()
            child = Child(self.command("evidence", scene, "--request", request, "--out", out),
                          self.env(), self.own, stream)
            try:
                ended = child.wait(timeout)
            finally:
                if child.code is None:
                    child.kill()
            seconds = time.perf_counter() - start
        status = STATUS.get(child.code, "crash") if ended else "timeout"
        peak = peak_bytes(child.usage) if child.usage else None
        self.peaks.append(peak)
        return status, seconds, True, peak, tail(output)

    def _resident(self, scene, request, out, timeout):
        start = time.perf_counter()
        first = self.child is None
        if first:
            self.errors = (self.own / "resident.txt").open("wb")
            self.child = Child(self.command("serve"), self.env(), self.own, subprocess.PIPE,
                               subprocess.PIPE, self.errors)
            self.lines = queue.Queue()
            self.pump = threading.Thread(target=pump, args=(self.child.process.stdout, self.lines), daemon=True)
            self.pump.start()
        job = {"scene": str(scene), "request": str(request), "out": str(out)}
        status, said = "timeout", []
        try:
            self.child.process.stdin.write((json.dumps(job) + "\n").encode())
            self.child.process.stdin.flush()
            while (left := start + timeout - time.perf_counter()) > 0:
                line = self.lines.get(timeout=left)
                if line is None:
                    status = "crash"
                    break
                reply = answer(line, str(out))
                if reply is not None:
                    status = STATUS.get(reply, "crash")
                    break
                said.append(line)
        except queue.Empty:
            pass
        except OSError:
            status = "crash"
        seconds = time.perf_counter() - start
        if status in ("crash", "timeout"):
            self.close()
        return status, seconds, first, None, "".join(said)[-4000:]

    def close(self):
        """End the open process. Returns its peak memory, which covers every request to it."""
        if self.child is None:
            return None
        child, self.child = self.child, None
        try:
            child.process.stdin.close()
        except OSError:
            pass
        if not child.wait(5):
            child.kill()
        self.pump.join(5)
        child.process.stdout.close()
        self.errors.close()
        peak = peak_bytes(child.usage) if child.usage else None
        self.peaks.append(peak)
        return peak


def pump(stream, lines):
    for line in stream:
        lines.put(line.decode("utf-8", "replace"))
    lines.put(None)


def answer(line, out):
    """Exit status in the reply to a request, or None for any other line."""
    if not line.startswith('{"evidence"'):
        return None
    try:
        data = json.loads(line)
        return data["exit"] if data["evidence"] == out else None
    except (ValueError, KeyError):
        return None


def tail(path, size=4000):
    data = path.read_bytes()
    return data[-size:].decode("utf-8", "replace")


def require_contract(binary):
    """Ask a symplect3d build whether it has the evidence commands of #189 to #191."""
    try:
        done = subprocess.run([binary, "scene", "contract"], capture_output=True, text=True, timeout=30)
        version = json.loads(done.stdout)["evidence_contract"] if done.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired, ValueError, KeyError, TypeError):
        version = None
    if version is None:
        raise Unavailable("this symplect3d build has no `scene evidence` command")
    if version != CONTRACT_VERSION:
        raise Unavailable(f"this symplect3d build has evidence contract {version}, not {CONTRACT_VERSION}")


def request_for(task, images, quality, size, samples, meshes=True):
    return {"schema_version": REQUEST_VERSION, "quality": quality, "size": list(size),
            "samples": samples, "meshes": meshes,
            "views": {view["name"]: {k: v for k, v in view.items() if k not in ("name", "render")}
                      for view in task["views"]},
            "images": [{"view": view, "stage": stage} for view, stage in images]}


# --- Speed and weight ----------------------------------------------------------------

P95_RUNS = 20  # With fewer values the 95th percentile is only the maximum.


def spread(seconds):
    """Median and 95th percentile by the nearest rank, in ms."""
    if not seconds:
        reason = not_measured("no run of this kind")
        return {"runs": 0, "median": reason, "p95": reason}
    values = sorted(1000 * s for s in seconds)
    p95 = (measured(round(values[math.ceil(0.95 * len(values)) - 1], 2), "ms")
           if len(values) >= P95_RUNS else not_measured(f"fewer than {P95_RUNS} runs"))
    return {"runs": len(values), "median": measured(round(statistics.median(values), 2), "ms"),
            "p95": p95}


def summary(outcomes):
    """First requests, which include the start of a process, apart from later ones."""
    good = [o for o in outcomes if o.status == "ok"]
    return {"first": spread([o.seconds for o in good if o.first]),
            "later": spread([o.seconds for o in good if not o.first]),
            "failed": len(outcomes) - len(good)}


def install_size(arm, binary):
    """Size of the executable, and of everything that an installation needs to run."""
    binary = Path(binary).resolve()
    whole = binary.stat().st_size
    bundle = next((p for p in binary.parents if p.suffix == ".app"), None)
    if arm == "blender" and bundle:
        whole = sum(p.lstat().st_size for p in bundle.rglob("*") if p.is_file() and not p.is_symlink())
    elif arm == "blender":
        return {"executable": measured(binary.stat().st_size, "bytes"),
                "installation": not_measured("the size is only known for a macOS application")}
    return {"executable": measured(binary.stat().st_size, "bytes"),
            "installation": measured(whole, "bytes")}
