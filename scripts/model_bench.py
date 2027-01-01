#!/usr/bin/env python3
"""Modeling benchmark: the same agent builds the same tasks with two engines.

    plan    fix the runs of a campaign, their order, rules and tasks
    run     do the runs that are still open, one after the other
    status  show every attempt, also failed and repeated ones
    replay  evaluate a submitted scene again and compare the hashes
    speed   time previews and measure memory and size, without an agent

Rules, limits and the contract of the engines are in docs/modeling-benchmark.md.
Exit codes: 0 done, 1 a run or comparison failed, 2 invalid arguments."""

import argparse
import base64
import contextlib
import datetime
import getpass
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

import cv2
import numpy as np

import model_engine as engines
import model_geometry as geometry
from bench import describe_machine, load_average, positive
from model_engine import ROOT, file_hash, measured, not_measured

DATA = ROOT / "benchmarks/modeling"
RECORD_VERSION = 1
TOOLS = {
    "check": "Run the scene file. Returns its log and the scripted conditions, without pictures.",
    "preview": "Run the scene file. Returns its log, the scripted conditions and one picture with "
               "every fixed camera.",
    "submit": "Hand in the scene file. Ends the work if every scripted condition holds."}
# Every status that is a result. The rules name the ones that are repeated. There is no other.
RESULTS = ("submitted", "gave_up", "time_limit", "token_limit", "revision_limit", "overran", "agent_error")
LAST_WORDS_S = 600  # For an agent whose scene was accepted. More would be an endless run.
TOKENS = {"input": "input_tokens", "cache_creation": "cache_creation_input_tokens",
          "cache_read": "cache_read_input_tokens", "output": "output_tokens"}


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")


def write_atomic(path, text):
    """A reader sees the old file or the whole new one, also after a power cut. Returns the hash
    of what was written."""
    path, data = Path(path), text.encode()
    temporary = path.with_name(path.name + ".part")
    with temporary.open("wb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)
    return sha256(data)


def write_json(path, data):
    return write_atomic(path, json.dumps(data, indent=2, ensure_ascii=False) + "\n")


# --- Private data --------------------------------------------------------------------

# Ways to log the agent program in, by the variable that holds the secret. Only the way is recorded.
SECRETS = {"ANTHROPIC_API_KEY": "api_key", "CLAUDE_CODE_OAUTH_TOKEN": "oauth_token"}
MAIL = re.compile(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+")
# Fields that hold a name of the benchmark or of a program, and no free text. A user can be called
# like a part of one. Only a value that looks like a name is kept. Any other field is cleaned.
IDENTIFIERS = {
    "account", "arm", "campaign", "check", "effort", "event", "failed", "id", "kind", "mode", "model", "models",
    "program", "purpose", "role", "scene", "slot", "stage", "status", "subtype", "task", "tool",
    "tool_use_id", "tools", "type", "unit", "view", "warm_up"}
NAME = re.compile(r"[\w.:+() \[\]-]{1,120}")
HASH = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")


def private_terms():
    """Words that identify this computer or its user, and the secrets that the agent program gets."""
    host = socket.gethostname()
    terms = [str(Path.home()), getpass.getuser(), host, host.split(".")[0],
             *(os.environ.get(name, "") for name in SECRETS)]
    return sorted({t for t in terms if len(t) > 3}, key=len, reverse=True)


def redact(text, terms):
    for term in terms:
        text = re.sub(re.escape(term), "[private]", text, flags=re.I)
    return MAIL.sub("[mail]", text)


def redact_all(value, terms, identifier=False):
    if isinstance(value, str):
        kept = HASH.fullmatch(value) or identifier and NAME.fullmatch(value)
        return value if kept else redact(value, terms)
    if isinstance(value, list):
        return [redact_all(v, terms, identifier) for v in value]
    if isinstance(value, dict):
        return {k: redact_all(v, terms, k in IDENTIFIERS) for k, v in value.items()}
    return value


def redact_line(line, terms):
    """A line of a log. One that holds a JSON object keeps its identifiers."""
    try:
        event = json.loads(line)
    except ValueError:
        event = None
    if not isinstance(event, dict):
        return redact(line, terms)
    clean = redact_all(event, terms)
    return line if clean == event else json.dumps(clean, ensure_ascii=False) + "\n"


def redact_files(folder, terms):
    """Clean what an attempt left that was cut off. Meshes and pictures are no text."""
    for path in sorted(folder.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        try:
            text = path.read_bytes().decode("utf-8")
        except UnicodeDecodeError:
            continue
        if (clean := "".join(redact_line(line, terms) for line in text.splitlines(True))) != text:
            write_atomic(path, clean)


# --- Ledger --------------------------------------------------------------------------

class LedgerError(ValueError):
    """The ledger or a record was changed, or is incomplete."""


def moved(state, tries, event, rules):
    """State of a run after a line of the ledger, or None if the line is refused. `tries` counts
    the attempts that were started so far. Nothing else decides what may follow:

        open, retry      started   -> running
        running          finished  -> done       with one of RESULTS
                                   -> retry      with a status that the rules repeat
                                   -> exhausted  with such a status after the last repeat
        done, exhausted  nothing follows

    A `finished` line with any other status is refused.

    An attempt that was cut off stays `running` until `run` has recovered it. Its recovery is a
    `finished` line too: with the status of its record, or `interrupted` if there is none.
    """
    if event["event"] == "started":
        return "running" if state in ("open", "retry") and event["attempt"] == tries + 1 else None
    if state != "running" or event["attempt"] != tries:
        return None
    if event["status"] in rules["retryable"]:
        return "retry" if tries <= rules["max_retries"] else "exhausted"
    return "done" if event["status"] in RESULTS else None


def read_known(path, digest):
    """The bytes of a file, or None if they do not have that hash. Whoever needs the content takes
    it from here, because the file could be another one the next time."""
    path = Path(path)
    data = path.read_bytes() if path.is_file() and not path.is_symlink() else None
    return data if data is not None and sha256(data) == digest else None


class Campaign:
    """A plan that is fixed before the first run, and a ledger that only grows.

    Every line of the ledger holds the hash of the line before, and every finished attempt
    the hash of its record. `moved` says which line can follow. Every record names the plan and
    the `started` line that it was written for. So no attempt can be dropped, changed, given a
    second result or exchanged for one of another campaign.

    Every file is read once. Its hash is compared and its content is taken from the same bytes,
    so a file that changes later changes nothing here.
    """

    def __init__(self, folder):
        self.folder = Path(folder)
        self.ledger = self.folder / "ledger.jsonl"
        data = (self.folder / "plan.json").read_bytes()
        self.plan, self.plan_sha256 = geometry.parse_json(data), sha256(data)
        self.files, self.records = {}, {}  # Planned files by name, records by slot and attempt.
        self.events, self.heads, self.head = [], [], ""
        self._read()

    def _read(self):
        data = self.ledger.read_bytes()
        if not data.endswith(b"\n"):
            raise LedgerError("the last line of the ledger is incomplete. The command `run` repairs it")
        for number, line in enumerate(data.splitlines(), 1):
            event = json.loads(line)
            if event.get("previous") != self.head:
                raise LedgerError(f"ledger line {number} does not follow the line before")
            try:
                self._admit(event)
            except (LedgerError, KeyError, TypeError) as error:
                raise LedgerError(f"ledger line {number}: {error}") from None
            self.events.append(event)
            self.head = sha256(line)
            self.heads.append(self.head)
        if not self.events:
            raise LedgerError("the ledger is empty")

    def _admit(self, event):
        """Refuse a line that cannot follow the lines so far."""
        kind = event.get("event")
        if (kind == "planned") != (not self.events):
            raise LedgerError("a ledger starts with its plan, and has only one")
        if kind == "planned":
            if event["plan_sha256"] != self.plan_sha256:
                raise LedgerError("the plan differs from the one that the ledger started with")
            for name, digest in self.plan["files"].items():
                self.files[name] = (self.folder / name).read_bytes()
                if sha256(self.files[name]) != digest:
                    raise LedgerError(f"{name} changed after the plan")
            self.rules = geometry.parse_json(self.files["rules.json"])
        elif kind == "pinned":
            if event["program"] in self.pins():
                raise LedgerError(f"{event['program']} is fixed already")
        elif kind in ("started", "finished"):
            slot, slots = event["slot"], [s["slot"] for s in self.plan["slots"]]
            if slot not in slots:
                raise LedgerError(f"{slot} is not in the plan")
            state = self.state(slot)
            if moved(state, len(self.attempts(slot)), event, self.rules) is None:
                status = f", the status is {event.get('status')!r}" if kind == "finished" else ""
                raise LedgerError(f"{slot}: attempt {event['attempt']} cannot be {kind}, the run is {state}{status}")
            # The arms alternate, so that no arm gets the better hours of the service.
            if self.plan["purpose"] == "benchmark" and "open" in map(self.state, slots[:slots.index(slot)]):
                raise LedgerError(f"{slot} cannot start before the runs that the plan puts first")
        elif kind not in ("packet", "repaired"):
            raise LedgerError(f"unknown event {kind!r}")

    def append(self, event, **data):
        if event == "started":  # Two copies of a campaign can start the same attempt in the same second.
            data["attempt_id"] = secrets.token_hex(16)
        line = json.dumps({"event": event, "time": now(), **data, "previous": self.head},
                          ensure_ascii=False).encode()
        self._admit(json.loads(line))
        with self.ledger.open("ab") as stream:
            stream.write(line + b"\n")
            stream.flush()
            os.fsync(stream.fileno())
        self.head = sha256(line)
        self.heads.append(self.head)
        self.events.append(json.loads(line))

    @classmethod
    def create(cls, folder, plan, files):
        folder = Path(folder)
        folder.mkdir(parents=True)
        (folder / "tasks").mkdir()
        (folder / "runs").mkdir()
        for name, data in files.items():
            (folder / name).write_bytes(data)
        plan = {**plan, "files": {name: sha256(data) for name, data in files.items()}}
        first = {"event": "planned", "time": now(),
                 "plan_sha256": write_json(folder / "plan.json", plan), "previous": ""}
        write_atomic(folder / "ledger.jsonl", json.dumps(first) + "\n")
        return cls(folder)

    def pins(self):
        """The engine of every arm, the agent program and the way it logs in, as they were when
        they were first used."""
        return {e["program"]: e["identity"] for e in self.events if e["event"] == "pinned"}

    def pin(self, program, identity):
        """Fix a program for the whole campaign, or refuse another one."""
        known = self.pins().get(program)
        if known is None:
            self.append("pinned", program=program, identity=identity)
        elif known != identity:
            raise LedgerError(f"the {program} is not the one that the campaign started with. "
                              "Use that one again, or make a new plan")

    def task(self, name):
        return geometry.parse_task(self.files[f"tasks/{name}.json"])

    def attempts(self, slot):
        """Started attempts of a slot, each with the hash of its line, and its finish if there is one."""
        found = [{**e, "start_sha256": head} for e, head in zip(self.events, self.heads)
                 if e["event"] == "started" and e["slot"] == slot]
        for event in self.events:
            if event["event"] == "finished" and event["slot"] == slot:
                found[event["attempt"] - 1]["finish"] = event
        return found

    def state(self, slot):
        """open, running, retry, done or exhausted. See `moved`."""
        state, tries = "open", 0
        for event in self.events:
            if event["event"] in ("started", "finished") and event["slot"] == slot:
                state = moved(state, tries, event, self.rules)
                tries += event["event"] == "started"
        return state

    def directory(self, slot, attempt):
        return self.folder / "runs" / slot / str(attempt)

    def verify(self):
        """Every attempt is in the ledger, and every record is the one that was written."""
        self.records, known = {}, set()
        for slot in (s["slot"] for s in self.plan["slots"]):
            for attempt in self.attempts(slot):
                known.add(self.directory(slot, attempt["attempt"]))
                if "finish" in attempt:
                    self.check(attempt, self.load(attempt))
        stray = {p for p in (self.folder / "runs").glob("*/*") if p.is_dir()} - known
        if stray:
            raise LedgerError(f"attempts without a line in the ledger: "
                              f"{sorted(str(p.relative_to(self.folder)) for p in stray)}")

    def check(self, attempt, record):
        """Refuse a record that is not the one of this attempt, or that cannot hold its result.
        Asked before the attempt gets its end, also in a recovery, and at every later look."""
        slot, number = attempt["slot"], attempt["attempt"]
        expected = {"plan_sha256": self.plan_sha256, "start_sha256": attempt["start_sha256"], "slot": slot,
                    "attempt": number, "status": attempt.get("finish", record)["status"]}
        if any(record.get(name) != value for name, value in expected.items()):
            raise LedgerError(f"{slot}: the record of attempt {number} belongs to another plan or start. "
                              "Put back the folder of this attempt")
        if record["artifacts"] != artifacts(self.directory(slot, number)):
            raise LedgerError(f"{slot}: files of attempt {number} are missing, changed or new")
        if record["status"] not in self.rules["retryable"] and (why := self.fault(record)):
            raise LedgerError(f"{slot}: {why}")

    def fault(self, record):
        """Why this record cannot hold a result, or None.

        A result counts only from the programs, the login and the model that the campaign fixed.
        In a benchmark the engine must also have run as the rules say, each start of it with a warm-up.
        """
        pins, engine = self.pins(), (record.get("environment") or {}).get("engine") or {}
        programs, agent, starts = record.get("programs") or {}, record.get("agent") or {}, engine.get("starts") or []
        models = agent.get("models")
        if None in map(pins.get, (record["arm"], "agent", "login")) or programs != {
                "engine": pins[record["arm"]], "agent": pins["agent"]}:
            return "the record names other programs than the ledger"
        if {engine.get("sha256"), *(s.get("sha256") for s in starts)} != {programs["engine"]["executable_sha256"]}:
            return "the record names other programs than the ledger: another engine ran"
        if agent.get("account") != pins["login"]:
            return "the record names another login than the ledger"
        # A run that reached a limit before the first answer has no model yet.
        if models != [self.rules["model"]] and (models or record["status"] == "submitted"):
            return "the record names other models than the rules"
        if self.plan["purpose"] != "benchmark":
            return None
        if engine.get("mode") != self.rules["engine_mode"] or engine.get("sandboxed") is not True:
            return "the engine did not run in the sandbox and in the way of the rules"
        if not starts or any(start.get("warm_up") != "ok" for start in starts):
            return "the engine was not warmed up at each start"
        return None

    def load(self, attempt):
        """Record of a finished attempt, as the ledger knows it."""
        slot, number = attempt["slot"], attempt["attempt"]
        if (slot, number) not in self.records:
            data = read_known(self.directory(slot, number) / "record.json", attempt["finish"]["record_sha256"])
            if data is None:
                raise LedgerError(f"{slot}: the record of attempt {number} is missing or changed")
            self.records[slot, number] = geometry.parse_json(data)
        return self.records[slot, number]

    def record(self, slot):
        """Record of the last finished attempt."""
        finished = [a for a in self.attempts(slot) if "finish" in a]
        return self.load(finished[-1]) if finished else None

    @classmethod
    @contextlib.contextmanager
    def locked(cls, folder):
        """Only one process runs or writes a campaign, so runs never share the computer.

        A power cut can leave half a line at the end of the ledger. A new line that says so takes
        its place in one step, so the repair leaves its trace also if it is cut off itself.
        """
        import fcntl
        folder = Path(folder)
        with (folder / "lock").open("w") as stream:
            try:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise LedgerError("another process is running this campaign") from None
            data = (folder / "ledger.jsonl").read_bytes()
            whole = data[:data.rfind(b"\n") + 1]
            torn = data[len(whole):]
            if torn and whole:
                line = {"event": "repaired", "time": now(), "removed_bytes": len(torn),
                        "removed_sha256": sha256(torn), "previous": sha256(whole.splitlines()[-1])}
                write_atomic(folder / "ledger.jsonl", whole.decode() + json.dumps(line) + "\n")
            yield cls(folder)


def artifacts(folder):
    """Hash of every file of an attempt but its record, which holds these hashes."""
    return {path.relative_to(folder).as_posix(): file_hash(path) for path in sorted(folder.rglob("*"))
            if path.is_file() and path != folder / "record.json"}


# --- Records -------------------------------------------------------------------------

def base_record(campaign, slot, attempt, retry_reason):
    """What every record says. Attempt 0 was never started."""
    plan = campaign.plan
    start = campaign.attempts(slot["slot"])[attempt - 1]["start_sha256"] if attempt else None
    return {"schema_version": RECORD_VERSION, "kind": "modeling_run", "campaign": plan["campaign"],
            "purpose": plan["purpose"], "slot": slot["slot"], "task": slot["task"], "arm": slot["arm"],
            "repeat": slot["repeat"], "attempt": attempt, "retry_reason": retry_reason,
            "plan_sha256": campaign.plan_sha256, "start_sha256": start,
            "started": now(), "files": plan["files"], "commit": plan["commit"]}


def empty_metrics(reason):
    """Every metric exists in every record. What was not measured says so, and is never 0."""
    names = ["time_to_submission", "active_time", "harness_time", "engine_time", "final_render",
             "api_time", "revisions", "engine_peak_memory", "engine_warm_up"]
    return {**{name: not_measured(reason) for name in names},
            "tokens": {name: not_measured(reason) for name in [*TOKENS, "fresh", "processed"]},
            "previews": engines.summary([])}


def finish_record(record, status, detail, terms):
    record.update(finished=now(), status=status, detail=detail)
    return redact_all(record, terms)


def environment(campaign, engine):
    machine = describe_machine()
    machine.pop("rustc", None)
    memory = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
    return {**machine, "memory_bytes": memory, "python": platform.python_version(),
            "opencv": cv2.__version__, "numpy": np.__version__, "load_start": load_average(),
            "engine": {"arm": engine.arm, "mode": engine.mode, "sandboxed": engine.sandboxed,
                       "sha256": file_hash(engine.program),  # What runs, which can be a copy.
                       "size": engines.install_size(engine.arm, engine.binary)}}


# --- Pictures for the agent ----------------------------------------------------------

def sheet(tiles, columns=3):
    """Labelled pictures of one size in rows."""
    h, w = tiles[0][1].shape[:2]
    made = []
    for label, image in tiles:
        tile = np.full((h + 24, w, 3), 30, np.uint8)
        tile[24:] = image
        cv2.putText(tile, label, (6, 17), cv2.FONT_HERSHEY_SIMPLEX, 0.5, (240, 240, 240), 1, cv2.LINE_AA)
        made.append(tile)
    while len(made) % columns:
        made.append(np.full_like(made[0], 30))
    return np.vstack([np.hstack(made[i:i + columns]) for i in range(0, len(made), columns)])


def reference_sheet(task, objects):
    drawn = geometry.pictures(geometry.merge(objects.values()), task["views"], (480, 360))
    return sheet([(f"{name}: reference {kind}", drawn[name][kind])
                  for kind in ("silhouette", "clay") for name in drawn], len(task["views"]))


def task_prompt(template, task, conditions, engine_text):
    def number(v):
        return f"{v:g}" if isinstance(v, (int, float)) else str(v)

    def view(v):
        lens = (f"orthographic, {v['height_m']:g} high" if v["projection"] == "orthographic"
                else f"perspective, vertical field of view {v['fov_y_deg']:g} degrees")
        return f"- {v['name']}: at {tuple(v['position'])}, looks at {tuple(v['target'])}, {lens}"
    allowed = [f"- {c['check']}: " + (" to ".join(number(v) for v in c["expected"][:2])
                                     if len(c["expected"]) > 1 else "only the names above")
               for c in conditions]
    limits = task["limits"]
    return template.format(
        title=task["title"], brief="\n\n".join(task["brief"]), conditions="\n".join(allowed),
        owner="\n".join(f"- {line}" for line in task["owner_judges"]),
        views="\n".join(map(view, task["views"])),
        rendered=", ".join(v["name"] for v in task["views"] if v.get("render")),
        minutes=f"{limits['active_s'] / 60:g}", tokens=f"{limits['fresh_tokens']:,}",
        revisions=limits["revisions"], engine=engine_text)


def condition_text(results):
    failed = [r for r in results if r["status"] != "pass"]
    lines = [f"{len(results) - len(failed)} of {len(results)} scripted conditions hold."]
    return "\n".join(lines + [f"FAIL {r['check']}: measured {r['measured']}, expected {r['expected']}"
                              for r in failed])


# --- One attempt ---------------------------------------------------------------------

class Stop(Exception):
    def __init__(self, status, detail):
        super().__init__(detail)
        self.status, self.detail = status, detail


class Stopwatch:
    """Adds up the time in which it runs, and the time in which it is halted."""

    def __init__(self, clock=time.perf_counter):
        self.clock, self.mark, self.running = clock, None, False
        self.ran = self.halted = 0.0

    def switch(self, running):
        moment = self.clock()
        if self.mark is not None:
            if self.running:
                self.ran += moment - self.mark
            else:
                self.halted += moment - self.mark
        self.mark, self.running = moment, running

    def seconds(self):
        return self.ran + (self.clock() - self.mark if self.running else 0.0)


class Session:
    """The tools of one agent: runs its scene, checks it, counts and keeps the clock.

    The clock runs while the agent or its engine works. It stands still while the harness
    itself checks and draws, and during the final render.
    """

    def __init__(self, task, rules, engine, work, keep, clock=time.perf_counter):
        self.task, self.rules, self.engine, self.keep = task, rules, engine, keep
        self.scene = work / engines.SCENE_FILES[engine.arm]
        self.reference = geometry.reference(task)
        self.targets = geometry.silhouettes(task, self.reference)
        self.watch, self.busy = Stopwatch(clock), threading.Lock()
        self.engine_s, self.revisions, self.last = 0.0, 0, None
        self.calls, self.previews = [], []
        self.ended_by = None    # Stop that closed the session
        self.submission = None  # Evidence folder, hashes and checks of the accepted scene
        self.final_render = 0.0
        self.overran = False    # The agent did not stop after its scene was accepted

    def begin(self):
        self.watch.switch(True)

    def active(self):
        """Seconds of work so far, or until the session ended."""
        return self.watch.seconds()

    def harness(self):
        return self.watch.halted - self.final_render

    def end(self, status, detail):
        if self.ended_by is None:
            self.ended_by = Stop(status, detail)
            self.watch.switch(False)
            self.watch.mark = None

    def call(self, name):
        """Answer a tool call with a list of text and PNG parts."""
        with self.busy:
            if self.ended_by:
                return [f"The work has ended: {self.ended_by.detail}"]
            entry = {"tool": name, "at_s": round(self.active(), 3)}
            self.calls.append(entry)
            self.watch.switch(False)
            try:
                return self._call(name, entry)
            finally:
                if self.ended_by is None:
                    self.watch.switch(True)

    def _run(self, text, request, quality):
        """Run the engine. The clock runs for everything but its warm-up and the final render."""
        self.engine.warm(self.rules["engine_timeout_s"]["preview"])
        if quality != "final":
            self.watch.switch(True)
        outcome = self.engine.evidence(text, request, self.rules["engine_timeout_s"][quality])
        if self.ended_by is None:
            self.watch.switch(False)
        return outcome

    def _call(self, name, entry):
        if self.scene.is_symlink() or not self.scene.is_file():
            entry["status"] = "no_file"
            return [f"There is no {self.scene.name} yet."]
        text = self.scene.read_text(encoding="utf-8", errors="replace")
        digest = sha256(text.encode())
        if digest != self.last:
            if self.revisions >= self.task["limits"]["revisions"]:
                self.end("revision_limit", "every allowed revision was used")
                return ["The work has ended: every allowed revision was used."]
            self.revisions += 1
            self.last = digest
            (self.keep / "revisions").mkdir(exist_ok=True)
            (self.keep / "revisions" / f"{self.revisions:03d}-{self.scene.name}").write_text(
                text, encoding="utf-8")
        entry.update(revision=self.revisions, scene_sha256=digest)
        size = self.task["size"]["preview"]
        looks = [(v["name"], "final") for v in self.task["views"] if v.get("render")]
        request = engines.request_for(self.task, looks if name == "preview" else [], "preview", size,
                                      self.rules["samples"]["preview"])
        outcome = self._run(text, request, "preview")
        self.engine_s += outcome.seconds
        entry.update(engine_s=round(outcome.seconds, 3), status=outcome.status, first=outcome.first)
        if name == "preview":
            self.previews.append(outcome)
        log = f"Log of the engine:\n{outcome.log.strip()[-3000:] or '(empty)'}"
        if outcome.status != "ok":
            return [f"The scene did not run ({outcome.status}).\n{log}"]
        try:
            evidence = geometry.load_evidence(outcome.out)
            results = geometry.check_geometry(self.task, evidence.objects, self.targets)
            looks = [(f"{view}: your render", image) for (view, _), image in evidence.images.items()]
            if engines.confirm(outcome, request, evidence) is None:  # The shapes may still be right.
                looks, entry["status"] = [], outcome.status
                log = f"The render cannot be used: {outcome.log.splitlines()[-1]}\n{log}"
            whole = geometry.merge(evidence.objects.values())
            drawn = geometry.pictures(whole, self.task["views"], size) if name == "preview" else {}
        except geometry.EvidenceError as error:
            outcome.status = entry["status"] = "invalid_output"
            return [f"The scene cannot be checked: {error}\n{log}"]
        finally:
            shutil.rmtree(outcome.out, ignore_errors=True)
        entry["failed"] = [r["check"] for r in results if r["status"] != "pass"]
        said = f"{condition_text(results)}\n{log}"
        if name == "preview":
            tiles = [(f"{view}: your shape", made["clay"]) for view, made in drawn.items()] + looks
            return [said, geometry.png_bytes(sheet(tiles))]
        if name == "submit":
            if not geometry.passed(results):
                return [f"Not accepted.\n{said}"]
            return self._submit(text, entry)
        return [said]

    def _submit(self, text, entry):
        """Run the scene again for the final pictures, and judge only what this run wrote. A scene
        can build another shape now than in the run before.

        The clock stands still, because the time of a final render must not decide the
        comparison. It is recorded apart.
        """
        size = self.task["size"]["final"]
        request = engines.request_for(self.task, geometry.wanted_images(self.task), "final", size,
                                      self.rules["samples"]["final"])
        outcome = self._run(text, request, "final")
        self.final_render += outcome.seconds
        entry["final_s"] = round(outcome.seconds, 3)
        problem, results, folder = outcome.log.strip()[-2000:], [], self.keep / "submission"
        if outcome.status == "ok":
            try:
                # The copy is judged and kept, so nothing can change in between.
                geometry.copy_evidence(outcome.out, folder)
                evidence = geometry.load_evidence(folder)
                results = (geometry.check_geometry(self.task, evidence.objects, self.targets)
                           + geometry.check_images(self.task, evidence, size, self.rules["mask_min_iou"]))
                problem = condition_text(results)
            except geometry.EvidenceError as error:
                problem, results = str(error), []
        if not geometry.passed(results):
            shutil.rmtree(folder, ignore_errors=True)
            shutil.rmtree(outcome.out, ignore_errors=True)
            entry["status"] = "final_render_failed"
            return [f"Not accepted. The final run failed ({outcome.status}).\n{problem}"]
        (folder / self.scene.name).write_text(text, encoding="utf-8")
        images, meshes = evidence_hashes(folder)
        self.submission = {
            "scene": self.scene.name, "scene_sha256": sha256(text.encode()), "checks": results,
            "engine": evidence.engine, "images": images, "meshes_sha256": meshes}
        self.end("submitted", "the scene was accepted")
        return ["Accepted. The work is finished. Stop here."]


def evidence_hashes(folder):
    """Hashes of the pictures, and of the meshes by object name, in a copy of the harness."""
    manifest = geometry.load_json(folder / "manifest.json")
    return ([{"view": item["view"], "stage": item["stage"], "path": f"submission/{item['path']}",
              "sha256": file_hash(folder / item["path"])} for item in manifest["images"]],
            {item["name"]: file_hash(folder / item["mesh"]) for item in manifest["objects"]})


class ToolServer(threading.Thread):
    """Speaks the Model Context Protocol with the agent over a local socket."""

    def __init__(self, session, path):
        super().__init__(daemon=True)
        self.session = session
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.bind(str(path))
        self.socket.listen(1)

    def run(self):
        # Only errors of the socket itself mean nothing: the agent or the harness closed it.
        with contextlib.suppress(OSError):
            while True:
                connection, _ = self.socket.accept()
                with contextlib.suppress(OSError), connection, connection.makefile("rwb") as stream:
                    for line in stream:
                        reply = self.contained(line)
                        if reply is not None:
                            stream.write(json.dumps(reply).encode() + b"\n")
                            stream.flush()

    def contained(self, line):
        """Answer a message. A fault of the harness, such as a full disk, ends the attempt."""
        try:
            return self.answer(json.loads(line))
        except Exception as error:
            self.session.end("harness_error", f"{type(error).__name__}: {error}")
            return None

    def answer(self, message):
        if "id" not in message:
            return None
        method, params = message.get("method"), message.get("params") or {}
        if method == "initialize":
            result = {"protocolVersion": params.get("protocolVersion", "2025-06-18"),
                      "capabilities": {"tools": {}}, "serverInfo": {"name": "bench", "version": "1"}}
        elif method == "tools/list":
            result = {"tools": [{"name": name, "description": text,
                                 "inputSchema": {"type": "object", "properties": {}}}
                                for name, text in TOOLS.items()]}
        elif method == "tools/call" and params.get("name") in TOOLS:
            result = {"content": [
                {"type": "text", "text": part} if isinstance(part, str) else
                {"type": "image", "mimeType": "image/png", "data": base64.b64encode(part).decode()}
                for part in self.session.call(params["name"])]}
        elif method == "ping":
            result = {}
        else:
            return {"jsonrpc": "2.0", "id": message["id"],
                    "error": {"code": -32601, "message": "unknown method or tool"}}
        return {"jsonrpc": "2.0", "id": message["id"], "result": result}

    def close(self):
        self.socket.close()


def relay(path):
    """Started by the agent program. Copies lines between it and the harness."""
    connection = socket.socket(socket.AF_UNIX)
    connection.connect(path)
    stream = connection.makefile("rwb")

    def back():
        for line in stream:
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
        os._exit(0)
    threading.Thread(target=back, daemon=True).start()
    for line in sys.stdin.buffer:
        stream.write(line)
        stream.flush()
    return 0


class Usage:
    """Tokens of the agent. Streamed messages give a running lower bound, and the result the total."""

    def __init__(self):
        self.messages, self.result = {}, None
        self.models = set()  # Every model that the program named, when it started, worked or counted.

    def read(self, event):
        if event.get("type") == "system" and event.get("subtype") == "init":
            self.name(event.get("model"))
        elif event.get("type") == "assistant":
            message = event["message"]
            self.messages[message["id"]] = message["usage"]
            self.name(message.get("model"))
        elif event.get("type") == "result":
            self.result = event
            for model in event.get("modelUsage") or {}:
                self.name(model)

    def name(self, model):
        """A suffix such as [1m] is a setting. The program writes some messages itself."""
        if model and model != "<synthetic>":
            self.models.add(re.sub(r"\[.*\]$", "", model))

    def totals(self):
        """Counts by kind, and whether they are complete.

        They are not if the program was stopped. A message that was being written then is
        only counted in part.
        """
        if self.result and self.result.get("modelUsage"):
            names = {"input": "inputTokens", "cache_creation": "cacheCreationInputTokens",
                     "cache_read": "cacheReadInputTokens", "output": "outputTokens"}
            used = self.result["modelUsage"].values()
            return {kind: sum(u[name] for u in used) for kind, name in names.items()}, (
                self.result.get("subtype") == "success" and not self.result.get("is_error"))
        return {kind: sum(u.get(name) or 0 for u in self.messages.values())
                for kind, name in TOKENS.items()}, False

    def metrics(self):
        counts, complete = self.totals()
        if not complete:
            reason = f"the agent was cut off, at least {fresh(counts)} fresh tokens were counted"
            return {name: not_measured(reason) for name in [*TOKENS, "fresh", "processed"]}
        counts["fresh"] = fresh(counts)
        counts["processed"] = counts["fresh"] + counts["cache_read"]
        return {name: measured(value, "tokens") for name, value in counts.items()}


def fresh(counts):
    return counts["input"] + counts["cache_creation"] + counts["output"]


def agent_command(program, rules, prompt, socket_path):
    """The agent program without personal settings, memory, skills, plugins or a shell.

    The first line of the system prompt differs in every attempt. Without it a run would read
    the prompt from the cache that the run before had paid for.
    """
    system = f"Session {os.urandom(8).hex()}.\n\n{prompt}"
    server = {"mcpServers": {"bench": {"command": sys.executable, "args": [
        str(Path(__file__).resolve()), "_relay", str(socket_path)]}}}
    files = "Read,Write,Edit"
    return [program, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
            "--model", rules["model"], "--effort", rules["effort"],
            "--restricted", "--setting-sources", "", "--strict-mcp-config", "--mcp-config", json.dumps(server),
            "--settings", json.dumps({"attribution": {"commit": "", "pr": ""}, "includeGitInstructions": False}),
            "--tools", files, "--allowedTools", ",".join([files, *(f"mcp__bench__{t}" for t in TOOLS)]),
            "--permission-mode", "dontAsk", "--permission-prompts", "none", "--disable-slash-commands",
            "--no-session-persistence", "--system-prompt", system]


def agent_environment(root):
    """Only what the program needs, and the way it logs in. With a key or token, its settings
    folder is empty too."""
    env = {"HOME": str(Path.home()), "USER": getpass.getuser(), "PATH": "/usr/bin:/bin",
           "LANG": "en_US.UTF-8", "TERM": "dumb", "MCP_TOOL_TIMEOUT": "3600000",
           "MAX_MCP_OUTPUT_TOKENS": "60000", "DISABLE_AUTOUPDATER": "1",
           "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_DISABLE_CLAUDE_MDS": "1",
           "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1", "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1"}
    for name, way in SECRETS.items():
        if os.environ.get(name):
            settings = root / "settings"
            settings.mkdir()
            return {**env, name: os.environ[name], "CLAUDE_CONFIG_DIR": str(settings)}, way
    return env, "signed_in_account"


def run_agent(command, env, work, content, session, usage, transcript, terms, limits):
    """Run the agent program until it ends, a limit is reached or the harness fails."""
    errors = transcript.with_name("agent-errors.txt")
    with errors.open("w", encoding="utf-8") as kept:
        child = engines.Child(command, env, work, subprocess.PIPE, subprocess.PIPE, subprocess.PIPE)
        listener = threading.Thread(target=keep_errors, args=(child.process.stderr, kept, terms), daemon=True)
        listener.start()
        asked = None

        def watch():
            nonlocal asked
            while child.code is None:
                if asked is None:
                    tokens = fresh(usage.totals()[0])
                    if session.active() > limits["active_s"]:
                        session.end("time_limit", "the time limit was reached")
                    elif tokens > limits["fresh_tokens"]:
                        session.end("token_limit", "the token limit was reached")
                    if session.ended_by:
                        asked = time.monotonic()
                        # An accepted agent still says a last sentence.
                        grace = LAST_WORDS_S if session.submission else 0
                elif time.monotonic() - asked > grace + 20:
                    child.stop()
                elif time.monotonic() - asked > grace:
                    session.overran = session.submission is not None
                    child.stop(signal.SIGINT)
                time.sleep(0.25 if asked is None else 1)
        try:
            message = {"type": "user", "message": {"role": "user", "content": content}}
            session.begin()
            child.process.stdin.write(json.dumps(message).encode() + b"\n")
            child.process.stdin.close()
            threading.Thread(target=watch, daemon=True).start()
            with transcript.open("w", encoding="utf-8") as log:
                for line in child.process.stdout:
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    usage.read(event)
                    event.pop("credential_expires_at", None)
                    if event.get("type") == "rate_limit_event":
                        continue  # About the account, not about the work.
                    log.write(json.dumps(without_pictures(redact_all(event, terms)), ensure_ascii=False) + "\n")
                    log.flush()
            child.wait(30)
        finally:
            child.kill()
            child.process.stdout.close()
            listener.join(10)
    return child.code


def keep_errors(stream, kept, terms):
    """Nothing reaches the disk before it is clean, because the harness can be cut off at any time."""
    with stream, contextlib.suppress(ValueError):  # The file is closed if a stray process lives on.
        for line in stream:
            kept.write(redact(line.decode("utf-8", "replace"), terms))
            kept.flush()


def without_pictures(value):
    if isinstance(value, dict):
        if value.get("type") == "base64":
            return {**value, "data": "[picture]"}
        return {k: without_pictures(v) for k, v in value.items()}
    return [without_pictures(v) for v in value] if isinstance(value, list) else value


OUTSIDE = re.compile(r"overloaded|rate.?limit|usage limit|hit your .*limit|credit balance|connection|"
                     r"timed? ?out|log ?in\b|authenticat|internal server error|api error:? 5\d\d", re.I)


def failure(result, code):
    """Status and detail for an agent program that failed.

    A fault of the service or of the program says nothing about the work, so the run is repeated.
    Any other error, such as a context that grew too long, is a result of the work.
    """
    result = result or {}
    text = str(result.get("result") or result.get("subtype") or f"exit code {code}")
    status = result.get("api_error_status")
    outside = not result or OUTSIDE.search(text) or (status and status not in (400, 413))
    return "api_error" if outside else "agent_error", f"the agent program failed: {text[:300]}"


def verdict(session, usage, code, rules):
    """Status of an attempt, from what ended it. Returns status and detail."""
    if usage.models - {rules["model"]}:
        return "wrong_model", f"the agent program used {sorted(usage.models)}"
    if session.ended_by:
        status, detail = session.ended_by.status, session.ended_by.detail
        counts, complete = usage.totals()
        if status == "submitted" and fresh(counts) > session.task["limits"]["fresh_tokens"]:
            return "token_limit", "the final count is above the token limit"
        if status == "submitted" and session.active() > session.task["limits"]["active_s"]:
            return "time_limit", "the submission came after the time limit"
        if status == "submitted" and session.overran:
            return "overran", f"the agent went on for {LAST_WORDS_S} s after its scene was accepted"
        if status == "submitted" and not complete:
            status, detail = failure(usage.result, code)
            return status, f"the scene was accepted, but the final token count is missing: {detail}"
        return status, detail
    result = usage.result
    if result is None or result.get("is_error"):
        return failure(result, code)
    return "gave_up", "the agent stopped without an accepted submission"


def attempt_run(campaign, slot, number, retry_reason, folder, options, terms):
    """One attempt, from an empty directory to its record. Always cleans up its processes."""
    record = base_record(campaign, slot, number, retry_reason)
    task, rules, files = campaign.task(slot["task"]), campaign.rules, campaign.files
    record["metrics"] = empty_metrics("the attempt did not get that far")
    base = Path("/private/tmp") if Path("/private/tmp").is_dir() else Path(tempfile.gettempdir()).resolve()
    runs = base / "s3dbench"
    runs.mkdir(mode=0o700, exist_ok=True)
    root = Path(tempfile.mkdtemp(dir=runs))
    engine = server = session = None
    usage = Usage()
    try:
        work = root / "work"
        work.mkdir()
        engine = engines.Engine(slot["arm"], options.engine_mode or rules["engine_mode"], root / "engine",
                                options.binaries[slot["arm"]], warm_up=warm_up(slot["arm"], files, rules),
                                adapter=files["blender_evidence.py"])
        record["environment"] = environment(campaign, engine)
        if record["environment"]["engine"]["sha256"] != campaign.pins()[slot["arm"]]["executable_sha256"]:
            raise RuntimeError("the engine changed after it was checked")
        session = Session(task, rules, engine, work, folder)
        version = subprocess.run([options.agent, "--version"], capture_output=True, text=True).stdout.strip()
        guide, system = files[f"{slot['arm']}.md"].decode(), files["system.md"]
        if "{version}" in guide:
            shown = subprocess.run([engine.program, "--version"], capture_output=True, text=True).stdout
            guide = guide.replace("{version}", shown.split("\n")[0].removeprefix("Blender ").strip())
        reference = geometry.check_geometry(task, session.reference, session.targets)
        prompt = task_prompt(files["task.md"].decode(), task, reference, guide)
        picture = geometry.png_bytes(reference_sheet(task, session.reference))
        (folder / "prompt.md").write_text(prompt, encoding="utf-8")
        (folder / "reference.png").write_bytes(picture)
        env, account = agent_environment(root)
        record["agent"] = {"program": version, "model": rules["model"], "effort": rules["effort"],
                           "account": account, "tools": ["Read", "Write", "Edit", *TOOLS],
                           "prompt_sha256": sha256(prompt.encode()), "reference_sha256": sha256(picture),
                           "system_prompt_sha256": sha256(system)}
        server = ToolServer(session, root / "tools.sock")
        server.start()
        content = [{"type": "image", "source": {"type": "base64", "media_type": "image/png",
                                                "data": base64.b64encode(picture).decode()}},
                   {"type": "text", "text": prompt}]
        command = agent_command(options.agent, rules, system.decode(), root / "tools.sock")
        engine.warm(rules["engine_timeout_s"]["preview"])
        code = run_agent(command, env, work, content, session, usage, folder / "transcript.jsonl", terms,
                         task["limits"])
        status, detail = verdict(session, usage, code, rules)
        # Of the files that ran, and not of those that were looked at before.
        record["programs"] = {"engine": engines.identity(slot["arm"], engine.program),
                              "agent": engines.identity("agent", options.agent)}
    except engines.Unavailable:
        raise
    except KeyboardInterrupt:
        status, detail = "interrupted", "stopped by the operator"
    except Exception as error:  # Contained here, so that the other runs go on.
        status, detail = "harness_error", f"{type(error).__name__}: {error}"
    finally:
        peak = None
        if engine:
            engine.close()
            peak = max((p for p in engine.peaks if p), default=None)
        if server:
            server.close()
        shutil.rmtree(root, ignore_errors=True)
    if session and session.watch.ran:
        session.end(status, detail)
        record["metrics"] = session_metrics(session, usage, peak)
        record["calls"], record["submission"] = session.calls, session.submission
    if "agent" in record:
        record["agent"]["models"] = sorted(usage.models)
    if usage.result:
        record["agent"]["usage"] = usage.result.get("modelUsage", {})
        record["agent"]["refused_tools"] = len(usage.result.get("permission_denials", []))
    if "environment" in record:
        record["environment"]["load_end"] = load_average()
        record["environment"]["engine"]["starts"] = engine.starts
    return finish_record(record, status, detail, terms)


def speed_scene(arm):
    """Scene of this repository for the speed measurement and the warm-up. An arm may not have one yet."""
    return DATA / f"arms/{arm}_speed_scene{Path(engines.SCENE_FILES[arm]).suffix}"


def warm_up(arm, files, rules):
    """The scene and the request that every open process of an arm answers first, or None. Only
    a practice plan can lack the scene."""
    scene = files.get(speed_scene(arm).name)
    if scene is None:
        return None
    task = geometry.parse_task(files["speed_blocks.json"])
    view = next(v["name"] for v in task["views"] if v.get("render"))
    return scene.decode().replace("@EDIT@", "0"), engines.request_for(
        task, [(view, stage) for stage in geometry.STAGES], "preview", task["size"]["preview"],
        rules["samples"]["preview"])


def session_metrics(session, usage, peak):
    def seconds(value):
        return measured(round(value, 3), "s")
    metrics = empty_metrics("no accepted submission")
    if session.submission:
        metrics["time_to_submission"] = seconds(session.active())
    api = (usage.result or {}).get("duration_api_ms")
    if session.final_render:
        metrics["final_render"] = seconds(session.final_render)
    metrics.update(
        active_time=seconds(session.active()), harness_time=seconds(session.harness()),
        engine_time=seconds(session.engine_s), revisions=measured(session.revisions, "revisions"),
        api_time=seconds(api / 1000) if api is not None else not_measured("the agent program gave no value"),
        engine_peak_memory=measured(peak, "bytes") if peak else not_measured("the engine did not run"),
        engine_warm_up=seconds(session.engine.warm_s) if session.engine.warm_s else not_measured("no warm-up"),
        tokens=usage.metrics(), previews=engines.summary(session.previews))
    return metrics


# --- Commands ------------------------------------------------------------------------

def output_of(*command):
    return subprocess.run(command, capture_output=True, text=True, cwd=ROOT).stdout.strip()


def campaign_files(tasks, arms):
    """Everything that a campaign depends on, by name. `tasks` maps names to file contents."""
    files = {name: (DATA / name).read_bytes() for name in ("rules.json", "hidden.json")}
    files["public_tasks.json"] = public_tasks()
    files.update((f"tasks/{name}.json", data) for name, data in tasks.items())
    for path in [*sorted((DATA / "prompts").glob("*.md")), *(DATA / f"arms/{arm}.md" for arm in arms)]:
        if path.is_file():
            files[path.name] = path.read_bytes()
    for name in ("model_bench.py", "model_engine.py", "model_geometry.py", "model_judge.py"):
        files[name] = (ROOT / "scripts" / name).read_bytes()
    files["blender_evidence.py"] = engines.ADAPTER.read_bytes()
    files["speed_blocks.json"] = (DATA / "speed/speed_blocks.json").read_bytes()
    for path in map(speed_scene, arms):
        if path.is_file():
            files[path.name] = path.read_bytes()
    return files


def slots_for(tasks, arms, repeats):
    """Repeats outside, tasks inside, and the arm that goes first alternates."""
    return [{"slot": f"{task}-{arm}-{repeat}", "task": task, "arm": arm, "repeat": repeat}
            for repeat in range(1, repeats + 1) for index, task in enumerate(tasks)
            for arm in (arms if (repeat + index) % 2 else arms[::-1])]


def public_tasks():
    """Names and hashes of the public benchmark tasks, as a file of the plan."""
    found = {}
    for path in sorted((DATA / "tasks").glob("*.json")):
        data = path.read_bytes()
        if (spec := geometry.parse_json(data))["purpose"] == "benchmark":
            found[spec["id"]] = sha256(data)
    return (json.dumps(found, indent=2) + "\n").encode()


def sealed_tasks(data):
    """Labels of the committed hidden tasks by hash, from the content of hidden.json."""
    return {item["sha256"]: item["label"] for item in geometry.parse_json(data)["sealed"]}


def plan_problems(files, slots):
    """Why a benchmark with these files and runs could not be judged, and its hidden tasks.
    Nothing but the plan is read here, so the answer is the same before the first run and after
    the last one."""
    needed = ["rules.json", "hidden.json", "public_tasks.json", "speed_blocks.json", "system.md", "task.md"]
    for arm in engines.ARMS:  # Without the scene, the start of this engine would count as work.
        needed += [f"{arm}.md", speed_scene(arm).name]
    if missing := [name for name in needed if name not in files]:
        return [f"the plan lacks {name}, which both arms need" for name in missing], set()
    rules, public = (geometry.parse_json(files[name]) for name in ("rules.json", "public_tasks.json"))
    tasks = {name[len("tasks/"):-len(".json")]: sha256(data) for name, data in files.items()
             if name.startswith("tasks/")}
    sealed = sealed_tasks(files["hidden.json"])
    hidden = {name for name, digest in tasks.items() if digest in sealed}
    found = [f"the public task {name} is missing or changed" for name in public if tasks.get(name) != public[name]]
    found += [f"{name} is neither public nor committed" for name in tasks.keys() - public.keys() - hidden]
    found += [f"the committed hidden task {label} is missing" for digest, label in sealed.items()
              if digest not in tasks.values()]
    if len(hidden) < rules["min_hidden_tasks"]:
        found.append("no task matches a published commitment to a hidden task")

    def runs(planned):
        return sorted((s["slot"], s["task"], s["arm"], s["repeat"]) for s in planned)
    if runs(slots) != runs(slots_for(list(tasks), list(engines.ARMS), rules["repeats"])):
        found.append("the plan does not hold every task for both arms with the repeats of the rules")
    return found, hidden


def command_plan(args, error):
    contents = [path.read_bytes() for path in args.tasks]
    specs = [geometry.parse_task(data) for data in contents]
    purposes = {spec["purpose"] for spec in specs}
    if len(purposes) != 1:
        error("a campaign holds benchmark tasks or practice tasks, not both")
    purpose, rules = purposes.pop(), geometry.load_json(DATA / "rules.json")
    repeats = args.repeats or rules["repeats"]
    if purpose == "benchmark" and (repeats != rules["repeats"] or set(args.arms) != set(engines.ARMS)):
        error("benchmark tasks run with both arms and the repeats of rules.json")
    if purpose == "benchmark" and output_of("git", "status", "--porcelain"):
        error("commit every change first, so that the plan names the code that ran")
    names = [spec["id"] for spec in specs]
    if len(set(names)) != len(names):
        error("a task is named twice")
    files, slots = campaign_files(dict(zip(names, contents)), args.arms), slots_for(names, args.arms, repeats)
    if purpose == "benchmark" and (problems := plan_problems(files, slots)[0]):
        error("; ".join(problems))
    plan = {"schema_version": 1, "campaign": args.folder.name, "purpose": purpose, "created": now(),
            "commit": output_of("git", "rev-parse", "HEAD"), "repeats": repeats,
            "slots": slots}
    campaign = Campaign.create(args.folder, plan, files)
    print(f"{len(plan['slots'])} runs planned. Ledger head {campaign.head}")
    return 0


def check_code(campaign):
    """The code and prompts in use are the ones that the plan copied."""
    folders = {"rules.json": DATA, "hidden.json": DATA, "blender_evidence.py": DATA / "arms",
               "system.md": DATA / "prompts", "task.md": DATA / "prompts", "speed_blocks.json": DATA / "speed",
               **{name: DATA / "arms" for arm in engines.ARMS for name in (f"{arm}.md", speed_scene(arm).name)}}
    for name, digest in campaign.plan["files"].items():
        if name.startswith("tasks/"):
            continue
        found = (sha256(public_tasks()) if name == "public_tasks.json"
                 else file_hash(folders.get(name, ROOT / "scripts") / name))
        if found != digest:
            raise LedgerError(f"{name} changed after the plan. Use the planned code or make a new plan")


def close_unfinished(campaign, terms):
    """An attempt that has no end was cut off. It stays in the ledger as interrupted.

    If only the last line is missing, the record is already complete, and its result counts if
    the record was written for this attempt.
    """
    for slot in campaign.plan["slots"]:
        for attempt in campaign.attempts(slot["slot"]):
            if "finish" in attempt:
                continue
            folder = campaign.directory(slot["slot"], attempt["attempt"])
            folder.mkdir(parents=True, exist_ok=True)
            if (folder / "record.json").is_file():
                log_finish(campaign, slot, attempt["attempt"], folder)
                continue
            (folder / "record.json.part").unlink(missing_ok=True)  # The new record takes this name.
            redact_files(folder, terms)
            record = base_record(campaign, slot, attempt["attempt"], attempt["retry_reason"])
            record["started"] = attempt["time"]
            record["metrics"] = empty_metrics("the harness was cut off")
            finish(campaign, slot, attempt["attempt"], folder,
                   finish_record(record, "interrupted", "the harness was cut off", terms))


def finish(campaign, slot, number, folder, record):
    write_json(folder / "record.json", {**record, "artifacts": artifacts(folder)})
    log_finish(campaign, slot, number, folder)


def log_finish(campaign, slot, number, folder):
    data = (folder / "record.json").read_bytes()
    record = geometry.parse_json(data)
    campaign.check(campaign.attempts(slot["slot"])[number - 1], record)
    campaign.append("finished", slot=slot["slot"], attempt=number, status=record["status"],
                    detail=record["detail"], record_sha256=sha256(data))


def login():
    """The way the agent program logs in now, without any secret."""
    with tempfile.TemporaryDirectory() as folder:
        return agent_environment(Path(folder))[1]


def agent_fault(program):
    """Why the agent program cannot work, or None. Asked before an attempt starts, so that a
    missing program or login does not use up the repeats."""
    if not program or not shutil.which(program):
        return "the agent program was not found. Name it with --agent"
    with tempfile.TemporaryDirectory() as folder:
        env, account = agent_environment(Path(folder))
        try:
            if subprocess.run([program, "--version"], env=env, capture_output=True, timeout=60).returncode:
                return "the agent program does not start"
            if account in SECRETS.values():
                return None
            # The answer names the account, so nothing of it is shown.
            answer = subprocess.run([program, "auth", "status"], env=env, capture_output=True, timeout=60)
            signed_in = answer.returncode == 0 and json.loads(answer.stdout).get("loggedIn") is True
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            return f"the agent program does not answer: {type(error).__name__}"
    return None if signed_in else "the agent program is not signed in"


def command_run(args, error, attempt=attempt_run):
    terms = private_terms()
    if args.agent and shutil.which(args.agent):  # A link could lead to another version tomorrow.
        args.agent = str(Path(shutil.which(args.agent)).resolve())
    args.binaries = {arm: engines.resolved(arm, binary) for arm, binary in args.binaries.items()}
    with Campaign.locked(args.folder) as campaign:
        campaign.verify()
        check_code(campaign)
        close_unfinished(campaign, terms)
        done = 0
        for slot in campaign.plan["slots"]:
            state = campaign.state(slot["slot"])
            if state in ("done", "exhausted") or (args.count and done >= args.count):
                continue
            before = campaign.attempts(slot["slot"])
            number = len(before) + 1
            reason = None
            if before:
                last = before[-1]["finish"]
                reason = f"{last['status']}: {last['detail']}"
            missing = unavailable(slot["arm"], args, campaign.plan["files"])
            if missing:
                write_unavailable(campaign, slot, missing, terms)
                if campaign.plan["purpose"] == "benchmark":
                    raise engines.Unavailable("a benchmark keeps the order of its plan, so no later run was started")
                continue
            fault = agent_fault(args.agent)
            if fault:
                raise engines.Unavailable(f"{fault}. No attempt was started")
            check_code(campaign)  # Hours can lie between two attempts.
            campaign.pin(slot["arm"], engines.identity(slot["arm"], args.binaries[slot["arm"]]))
            campaign.pin("agent", engines.identity("agent", args.agent))
            campaign.pin("login", login())
            folder = campaign.directory(slot["slot"], number)
            campaign.append("started", slot=slot["slot"], attempt=number, retry_reason=reason)
            folder.mkdir(parents=True)
            print(f"{slot['slot']}: attempt {number}" + (f", again after {reason}" if reason else ""), flush=True)
            record = attempt(campaign, slot, number, reason, folder, args, terms)
            if record["status"] not in campaign.rules["retryable"] and (why := campaign.fault(record)):
                record.update(status="harness_error", detail=f"{why}. The attempt ended as {record['status']}")
            finish(campaign, slot, number, folder, record)
            print(f"{slot['slot']}: {record['status']}, {record['detail']}", flush=True)
            done += 1
            if record["status"] == "interrupted":
                break
    show_status(campaign)
    return 0


def unavailable(arm, args, files):
    """Why an arm cannot run here, or None."""
    if f"{arm}.md" not in files:
        return f"the plan has no guide for the {arm} arm"
    with tempfile.TemporaryDirectory() as folder:
        try:
            engines.Engine(arm, "process", Path(folder).resolve() / "engine", args.binaries[arm])
        except engines.Unavailable as reason:
            return str(reason)
    return None


def write_unavailable(campaign, slot, reason, terms):
    """Not an attempt: the arm never started. The record says that nothing was measured."""
    record = base_record(campaign, slot, 0, None)
    record["metrics"] = empty_metrics(reason)
    folder = campaign.folder / "not-measured"
    folder.mkdir(exist_ok=True)
    write_json(folder / f"{slot['slot']}.json", finish_record(record, "not_measured", reason, terms))
    print(f"{slot['slot']}: not measured, {reason}")


def show(metric):
    return f"{metric['value']} {metric['unit']}" if metric["status"] == "measured" else "not measured"


def show_status(campaign):
    for slot in campaign.plan["slots"]:
        attempts = campaign.attempts(slot["slot"])
        print(f"{slot['slot']}: {campaign.state(slot['slot'])}, {max(0, len(attempts) - 1)} repeated")
        for attempt in attempts:
            end = attempt.get("finish")
            if not end:
                print(f"  {attempt['attempt']}: running or cut off")
                continue
            record = campaign.load(attempt)
            metrics = record["metrics"]
            print(f"  {attempt['attempt']}: {end['status']}, active {show(metrics['active_time'])}, fresh "
                  f"{show(metrics['tokens']['fresh'])}, {show(metrics['revisions'])}"
                  + (f", again after {attempt['retry_reason']}" if attempt["retry_reason"] else ""))
    print(f"ledger head {campaign.head}")


def command_status(args, error):
    campaign = Campaign(args.folder)
    campaign.verify()
    show_status(campaign)
    return 0


@contextlib.contextmanager
def private_root():
    base = Path("/private/tmp") if Path("/private/tmp").is_dir() else Path(tempfile.gettempdir()).resolve()
    with tempfile.TemporaryDirectory(dir=base, prefix="s3dbench-") as folder:
        yield Path(folder)


def command_replay(args, error):
    """The same scene text must give the same meshes and pictures again."""
    campaign = Campaign(args.folder)
    campaign.verify()
    record = campaign.record(args.slot)
    if not record or record["status"] != "submitted":
        error(f"{args.slot} has no submission")
    task, rules, made = campaign.task(record["task"]), campaign.rules, record["submission"]
    name = f"submission/{made['scene']}"
    scene = read_known(campaign.directory(args.slot, record["attempt"]) / name, record["artifacts"][name])
    if scene is None:
        raise LedgerError(f"{args.slot}: {made['scene']} is not the one of its record. Nothing was run")
    with private_root() as root:
        engine = engines.Engine(record["arm"], "process", root / "engine", args.binaries[record["arm"]],
                                adapter=campaign.files["blender_evidence.py"])
        request = engines.request_for(task, geometry.wanted_images(task), "final", task["size"]["final"],
                                      rules["samples"]["final"])
        outcome = engine.evidence(scene.decode(), request, rules["engine_timeout_s"]["final"])
        if outcome.status != "ok":
            print(f"replay: {outcome.status}")
            return 1
        geometry.copy_evidence(outcome.out, root / "copy")
        found, meshes = evidence_hashes(root / "copy")
        program = engines.identity(record["arm"], engine.program)
    images = {(i["view"], i["stage"]): i["sha256"] for i in found}
    same = {"engine": program == record["programs"]["engine"],
            "meshes": meshes == made["meshes_sha256"],
            **{f"{i['view']} {i['stage']}": images.get((i["view"], i["stage"])) == i["sha256"]
               for i in made["images"]}}
    for name, equal in same.items():
        print(f"{name}: {'identical' if equal else 'DIFFERENT'}")
    return 0 if all(same.values()) else 1


def speed_rows(engine_for, mode, stage, template, request, runs, timeout):
    """Time a series of one-part edits. Every run changes the text, so nothing can be reused whole."""
    engine, outcomes = engine_for(mode), []
    try:
        for number in range(runs):
            text = template.replace("@EDIT@", f"{0.0001 * (number + 1):.4f}")
            outcome = engine.evidence(text, request, timeout)
            engines.confirm(outcome, request)
            shutil.rmtree(outcome.out, ignore_errors=True)
            outcomes.append(outcome)
    finally:
        engine.close()
    peak = max((p for p in engine.peaks if p), default=None)
    timed = summary_by_mode(outcomes, mode)
    return {"mode": mode, "stage": stage, "size": request["size"], "samples": request["samples"], **timed,
            "peak_memory": measured(peak, "bytes") if peak else not_measured("the engine did not run")}


def summary_by_mode(outcomes, mode):
    """`first` is the first request of the series. With a process per request, later ones
    start a process too, but find the files of the program in the memory of the system."""
    for number, outcome in enumerate(outcomes):
        outcome.first = number == 0
    return engines.summary(outcomes)


def builtin_rows(binary, size, runs):
    """What a build without scene text can show: whole renders of a built-in scene."""
    outcomes = []
    with tempfile.TemporaryDirectory() as folder:
        for number in range(runs):
            out = Path(folder) / str(number)
            with (Path(folder) / "log").open("wb") as log:
                start = time.perf_counter()
                child = engines.Child([binary, "render", "--scene", "sunset_pole_clouds", "--pass", "both",
                                       "--width", size[0], "--height", size[1], "--samples", 1, "--out", out],
                                      {"PATH": "/usr/bin:/bin"}, folder, log)
                child.wait(600)
                seconds = time.perf_counter() - start
                child.kill()
            outcome = engines.Outcome(engines.STATUS.get(child.code, "crash"), seconds, out, "", number == 0,
                                      engines.peak_bytes(child.usage))
            try:  # After the clock has stopped. Without both pictures the time says nothing.
                images = {(name, "final"): geometry.parse_png(geometry.read_inside(out, f"{name}_0000.png"))
                          for name in ("beauty", "clay")} if outcome.status == "ok" else {}
                geometry.check_rendered(geometry.Evidence({}, images, {}), {"size": list(size), "images": [
                    {"view": view, "stage": stage} for view, stage in images]})
            except geometry.EvidenceError:
                outcome.status = "invalid_output"
            shutil.rmtree(out, ignore_errors=True)
            outcomes.append(outcome)
    return {"mode": "process", "stage": "built-in scene sunset_pole_clouds, Beauty and Clay",
            "size": list(size), "samples": 1, **engines.summary(outcomes),
            "peak_memory": measured(max(o.peak_bytes for o in outcomes), "bytes")}


def command_speed(args, error):
    task = geometry.load_task(DATA / "speed/speed_blocks.json")
    rules, size = geometry.load_json(DATA / "rules.json"), task["size"]["preview"]
    binary = args.binaries[args.arm] or (engines.BLENDER if args.arm == "blender" else None)
    if binary is None or not Path(binary).is_file():
        error(f"give the {args.arm} program")
    template = speed_scene(args.arm)
    started, rows = load_average(), []
    with private_root() as root:
        made = []

        def engine_for(mode):
            made.append(mode)
            # The scene is the one of this repository, and a user would have the shaders from before.
            return engines.Engine(args.arm, mode, root / str(len(made)), Path(binary).resolve(), share_cache=True)
        try:
            if not template.is_file():
                raise engines.Unavailable(f"there is no speed scene for the {args.arm} arm yet")
            text = template.read_text(encoding="utf-8")
            view = next(v["name"] for v in task["views"] if v.get("render"))
            # A faster but simpler scene would not be the same work.
            checker = engine_for("process")
            request = engines.request_for(task, [], "preview", size, rules["samples"]["preview"])
            outcome = checker.evidence(text.replace("@EDIT@", "0"), request, 120)
            if outcome.status != "ok":
                print(f"speed: the scene fails: {outcome.status}\n{outcome.log}", file=sys.stderr)
                return 1
            results = geometry.check_geometry(task, geometry.load_evidence(outcome.out).objects,
                                              geometry.silhouettes(task, geometry.reference(task)))
            if not geometry.passed(results):
                print(f"speed: {condition_text(results)}", file=sys.stderr)
                return 1
            for mode in args.modes:
                for stage in args.stages:
                    request = engines.request_for(task, [(view, stage)], "preview", size,
                                                  rules["samples"]["preview"], meshes=False)
                    rows.append(speed_rows(engine_for, mode, stage, text, request, args.runs, 120))
        except engines.Unavailable as reason:
            rows += [{"mode": mode, "stage": stage, "size": size, "samples": rules["samples"]["preview"],
                      **engines.summary([]), "reason": str(reason),
                      "peak_memory": not_measured(str(reason))} for mode in args.modes for stage in args.stages]
    if args.arm == "symplect3d":
        rows.append(builtin_rows(Path(binary).resolve(), size, args.runs))
    machine = describe_machine()
    report = {"schema_version": 1, "kind": "modeling_speed", "arm": args.arm, "label": args.label,
              "time": now(), "task_sha256": file_hash(DATA / "speed/speed_blocks.json"),
              "runs": args.runs, "program": engines.identity(args.arm, binary),
              "program_size": engines.install_size(args.arm, binary), "rows": rows,
              "environment": {k: v for k, v in machine.items() if k != "rustc"} | {
                  "load": [started, load_average()]}}
    report = redact_all(report, private_terms())
    for row in rows:
        first, later = row["first"]["median"], row["later"]
        print(f"{args.arm} {row['mode']:<8} {row['stage']}: first {show(first)}, later median "
              f"{show(later['median'])}, p95 {show(later['p95'])}, peak {show(row['peak_memory'])}, "
              f"{row['failed']} failed")
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        write_json(args.json, report)
    return 1 if any(row["failed"] for row in rows) else 0


def parse_arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    programs = argparse.ArgumentParser(add_help=False)
    programs.add_argument("--symplect3d", type=Path, help="symplect3d program")
    programs.add_argument("--blender", type=Path, help=f"Blender program, by default {engines.BLENDER}")
    plan = commands.add_parser("plan")
    plan.add_argument("folder", type=Path, help="new folder below out/")
    plan.add_argument("--tasks", nargs="+", type=Path, required=True)
    plan.add_argument("--arms", nargs="+", choices=engines.ARMS, default=list(engines.ARMS))
    plan.add_argument("--repeats", type=positive, help="only for practice tasks")
    run = commands.add_parser("run", parents=[programs])
    run.add_argument("folder", type=Path)
    run.add_argument("--agent", default=shutil.which("claude"), help="agent program")
    run.add_argument("--engine-mode", choices=engines.MODES, help="only for practice tasks")
    run.add_argument("--count", type=positive, help="stop after this many attempts")
    commands.add_parser("status").add_argument("folder", type=Path)
    replay = commands.add_parser("replay", parents=[programs])
    replay.add_argument("folder", type=Path)
    replay.add_argument("slot")
    speed = commands.add_parser("speed", parents=[programs])
    speed.add_argument("arm", choices=engines.ARMS)
    speed.add_argument("--modes", nargs="+", choices=engines.MODES, default=list(engines.MODES))
    speed.add_argument("--stages", nargs="+", choices=geometry.STAGES, default=["draft", "final"])
    speed.add_argument("--runs", type=positive, default=engines.P95_RUNS + 1)
    speed.add_argument("--label", default="", help="name of the build, for example v0.6.0")
    speed.add_argument("--json", type=Path)
    args = parser.parse_args(argv)
    if hasattr(args, "blender"):
        args.binaries = {"symplect3d": args.symplect3d, "blender": args.blender}
    return parser, args


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if argv[:1] == ["_relay"]:
        return relay(argv[1])
    parser, args = parse_arguments(argv)
    try:
        if args.command == "run" and args.engine_mode and geometry.load_json(
                args.folder / "plan.json")["purpose"] != "practice":
            parser.error("the engine mode of benchmark tasks is in rules.json")
        return {"plan": command_plan, "run": command_run, "status": command_status, "replay": command_replay,
                "speed": command_speed}[args.command](args, parser.error)
    except (LedgerError, geometry.EvidenceError, engines.Unavailable, OSError) as error:
        print(f"model_bench: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
