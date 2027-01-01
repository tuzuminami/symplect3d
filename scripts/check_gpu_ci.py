#!/usr/bin/env python3
"""Check the output of the GPU job of Checks, so that a comparison that did not run fails it.

A cargo test run also passes when a test is ignored or removed, and a program that makes one
comparison of two exits with 0. Each command here names what the output has to hold.

    check_gpu_ci.py tests gpu|gpu_render LOG             output of cargo test --nocapture
    check_gpu_ci.py refused gpu|gpu_render|lib|cli LOG   output of cargo test without an adapter
    check_gpu_ci.py particles LOG                        output of examples/gpu_particles
    check_gpu_ci.py parity REPORT                        JSON of symplect3d parity
"""
import json
import re
import sys
from pathlib import Path

# Every test of these integration tests needs an adapter. The least numbers of tests and of
# "compared" lines. Lower them only when a test or a comparison is removed on purpose.
SUITES = {"gpu": (13, 2), "gpu_render": (6, 20)}
# The library and the command line also have tests without a GPU, so name the one that needs it.
NEEDS_ADAPTER = {
    "lib": "gpu::render::tests::the_shader_rounds_waves_like_the_cpu_across_powers_of_two",
    "cli": "the_gpu_renders_files_and_reports_its_distance_from_the_cpu",
}
NO_ADAPTER = "no GPU adapter found"
SCENES = ("sunset_pole_clouds", "snow_shore_macro")
ARITHMETIC = ("native f32", "integers only")
# 20,000 particles, each with a position and a velocity.
PARTICLE_WORDS = 120_000

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; "
                    r"\d+ measured; (\d+) filtered out;", re.MULTILINE)
FAILURE = re.compile(r"^---- (\S+) stdout ----$(.*?)(?=^---- |^failures:$)",
                     re.MULTILINE | re.DOTALL)
ONE_RESULT = "expected the result line of one test program"


def result(log):
    """The numbers of passed, failed, ignored and filtered tests of one test program."""
    found = RESULT.findall(log)
    return tuple(map(int, found[0])) if len(found) == 1 else None


def tests(suite, log):
    least_tests, least_compared = SUITES[suite]
    counts = result(log)
    if counts is None:
        return [ONE_RESULT]
    passed, failed, ignored, filtered = counts
    problems = [f"{count} tests {what}" for count, what in
                [(failed, "failed"), (ignored, "are ignored"), (filtered, "are filtered out")]
                if count]
    if passed < least_tests:
        problems.append(f"{passed} tests passed, at least {least_tests} are expected")
    compared = len(re.findall(r"compared [^\n]*? with the CPU", log))
    if compared < least_compared:
        problems.append(f"{compared} comparisons with the CPU ran, "
                        f"at least {least_compared} are expected")
    return problems


def refused(target, log):
    counts = result(log)
    if counts is None:
        return [ONE_RESULT]
    passed, failed, ignored, _ = counts
    failures = dict(FAILURE.findall(log))
    problems = []
    if target in SUITES:
        least = SUITES[target][0]
        if passed:
            names = re.findall(r"^test (\S+) \.\.\. ok$", log, re.MULTILINE)
            problems.append(f"{passed} tests passed without an adapter: {', '.join(names)}")
        if ignored:
            problems.append(f"{ignored} tests are ignored")
        if failed < least:
            problems.append(f"{failed} tests failed, at least {least} are expected")
        if len(failures) != failed:
            problems.append(f"{failed} tests failed, but the output of {len(failures)} is there")
        required = failures
    else:
        required = [NEEDS_ADAPTER[target]]
    for name in required:
        if name not in failures:
            problems.append(f"{name} did not fail without an adapter")
        elif NO_ADAPTER not in failures[name]:
            problems.append(f"{name} failed for another reason than '{NO_ADAPTER}'")
    return problems


def particles(log):
    problems = []
    for arithmetic in ARITHMETIC:
        line = (f"compared {PARTICLE_WORDS} words of {arithmetic} GPU state "
                "with the CPU: equal")
        count = log.splitlines().count(line)
        if count != 1:
            problems.append(f"{count} lines instead of 1: {line}")
    return problems


def parity(text):
    report = json.loads(text)
    rows = report["scenes"]
    problems = []
    for scene in SCENES:
        count = sum(row["scene"] == scene for row in rows)
        if count != 1:
            problems.append(f"{count} results instead of 1 for the scene {scene}")
    problems += [f"{row['scene']} did not pass" for row in rows if row["pass"] is not True]
    if report["pass"] is not True:
        problems.append("the report did not pass")
    return problems


# The arguments of each command before the file.
COMMANDS = {"tests": (tests, SUITES), "refused": (refused, (*SUITES, *NEEDS_ADAPTER)),
            "particles": (particles, None), "parity": (parity, None)}


def main(args):
    command, *rest = args or [""]
    check, targets = COMMANDS.get(command, (None, None))
    wanted = 1 if targets is None else 2
    if check is None or len(rest) != wanted or (targets is not None and rest[0] not in targets):
        print(__doc__, file=sys.stderr)
        return 2
    *target, path = rest
    try:
        problems = check(*target, Path(path).read_text(encoding="utf-8", errors="replace"))
    except (OSError, ValueError, KeyError, TypeError) as error:
        problems = [f"cannot read it: {error!r}"]
    name = " ".join([command, *target])
    for problem in problems:
        print(f"{name}: {problem}", file=sys.stderr)
    if not problems:
        print(f"{name}: ok")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
