"""Tests of the checks of the GPU job, and of the names they share with the code."""
import contextlib
import importlib.util
import io
import json
import re
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("check_gpu_ci", ROOT / "scripts/check_gpu_ci.py")
ci = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ci)

PASSING = [*ci.NEEDS_ADAPTER["lib"], *ci.NEEDS_ADAPTER["cli"],
           *(name for names in ci.WITHOUT_ADAPTER.values() for name in names)]


def output(name, text):
    return f"---- {name} stdout ----\n{text}\n\n"


def run(names, compared=None, ignored=(), failed=(), filtered=0):
    """What cargo test --show-output prints, with the comparisons of each test."""
    compared = ci.COMPARED if compared is None else compared
    log = f"\nrunning {len(names) + len(ignored) + len(failed)} tests\n"
    log += "".join(f"test {name} ... ok\n" for name in names)
    log += "".join(f"test {name} ... ignored, slow\n" for name in ignored)
    log += "".join(f"test {name} ... FAILED\n" for name in failed)
    log += "\nsuccesses:\n\n"
    for name in names:
        log += output(name, "testing llvmpipe\n"
                      + "compared sunset_pole_clouds with the CPU: {\n}\n" * compared.get(name, 0))
    log += "\nsuccesses:\n" + "".join(f"    {name}\n" for name in names)
    return log + (f"\ntest result: ok. {len(names)} passed; {len(failed)} failed; "
                  f"{len(ignored)} ignored; 0 measured; {filtered} filtered out; finished in 1s\n")


def refusals(names, passed=(), ignored=(), message=ci.NO_ADAPTER):
    """What cargo test prints without an adapter."""
    log = "".join(f"test {name} ... ok\n" for name in passed)
    log += "".join(f"test {name} ... ignored\n" for name in ignored)
    log += "".join(f"test {name} ... FAILED\n" for name in names)
    log += "\nfailures:\n\n"
    for name in names:
        log += output(name, f"thread '{name}' panicked at tests/x.rs:1:9:\n{message}\n"
                            "note: run with `RUST_BACKTRACE=1`")
    return log + "\nfailures:\n" + "".join(f"    {name}\n" for name in names)


def refusal(target):
    """The names of a correct run without an adapter."""
    return {"names": list(ci.NEEDS_ADAPTER[target]),
            "passed": list(ci.WITHOUT_ADAPTER.get(target, ()))}


def particles(*modes, words=ci.PARTICLE_WORDS, steps=ci.PARTICLE_STEPS):
    return "".join(f"compared {words} words of {mode} GPU state after {steps} steps "
                   "with the CPU: equal\n" for mode in modes)


def report(*scenes, passed=True, **picture):
    rows = [{"scene": scene, "pass": passed} for scene in scenes]
    return json.dumps({**ci.PICTURE, **picture, "scenes": rows, "pass": passed})


class Tests(unittest.TestCase):
    def found(self, problems, *parts):
        text = "\n".join(problems)
        for part in parts:
            self.assertIn(part, text)

    def test_complete_test_runs_pass(self):
        for suite in ["gpu", "gpu_render"]:
            with self.subTest(suite):
                self.assertEqual(ci.tests(suite, run(ci.NEEDS_ADAPTER[suite])), [])
        # The long tests stay ignored, and other tests may be there.
        log = run([*PASSING, "a_test_without_a_gpu"], ignored=ci.MAY_BE_IGNORED)
        self.assertEqual(ci.tests("others", log), [])

    def test_ignored_removed_and_silent_tests_fail(self):
        names = list(ci.NEEDS_ADAPTER["gpu_render"])
        region, both = names[1], names[2]
        moved = {**ci.COMPARED, both: 7, region: 1}
        for reason, log in [
            (f"{region} is ignored", run([names[0], *names[2:]], ignored=[region])),
            (f"{region} did not run", run([names[0], *names[2:], "a_new_test"])),
            (f"{region} failed", run([names[0], *names[2:]], failed=[region])),
            ("filtered out", run(names, filtered=2)),
            (f"{both}: 7 comparisons with the CPU, at least 8", run(names, compared=moved)),
            (f"{both}: 0 comparisons", run(names, compared={})),
            (f"{region} did not run", "error: could not compile\n"),
        ]:
            with self.subTest(reason):
                self.found(ci.tests("gpu_render", log), reason)

    def test_the_library_and_command_line_tests_have_to_run(self):
        for name in PASSING:
            with self.subTest(name):
                rest = [other for other in PASSING if other != name]
                self.found(ci.tests("others", run(rest)), f"{name} did not run")
                self.found(ci.tests("others", run(rest, ignored=[name])), f"{name} is ignored")
        self.found(ci.tests("others", run(PASSING, ignored=["gpu::tests::another"])),
                   "gpu::tests::another is ignored")

    def test_refusals_pass(self):
        for target in ci.NEEDS_ADAPTER:
            with self.subTest(target):
                self.assertEqual(ci.refused(target, refusals(**refusal(target))), [])
        # The library has tests without a GPU whose names contain "gpu".
        run_of_lib = refusal("lib")
        run_of_lib["passed"] = ["gpu::tests::the_probe_exposes_devices"]
        self.assertEqual(ci.refused("lib", refusals(**run_of_lib)), [])

    def test_a_refusal_has_the_expected_failures_and_no_others(self):
        for target, names in ci.NEEDS_ADAPTER.items():
            good = refusal(target)
            first, others = names[0], good["names"][1:]
            for reason, changed in [
                (f"{first} did not fail", {"names": others}),
                (f"{first} did not fail", {"names": others, "ignored": [first]}),
                (f"{first} failed for another reason", {"message": "index out of bounds"}),
                ("added failed, but is not listed", {"names": [*names, "added"]}),
                ("added is ignored", {"ignored": ["added"]}),
            ]:
                with self.subTest(target=target, reason=reason):
                    self.found(ci.refused(target, refusals(**{**good, **changed})), reason)
        gpu = refusal("gpu")
        gpu["passed"] = ["added"]
        self.found(ci.refused("gpu", refusals(**gpu)), "added passed without an adapter")

    def test_the_command_line_tests_that_refuse_by_themselves(self):
        # Ignored, or failing for another reason, they are not checked by cargo's exit status.
        good = refusal("cli")
        for name in ci.WITHOUT_ADAPTER["cli"]:
            rest = [other for other in good["passed"] if other != name]
            ignored = refusals(good["names"], passed=rest, ignored=[name])
            failing = refusals([*good["names"], name], passed=rest)
            with self.subTest(name):
                self.found(ci.refused("cli", ignored), f"{name} is ignored",
                           f"{name} did not run")
                self.found(ci.refused("cli", failing), f"{name} failed, but is not listed")

    def test_particles_need_both_kinds_of_arithmetic(self):
        native, integers = ci.ARITHMETIC
        self.assertEqual(ci.particles(particles(native, integers)), [])
        for log, missing in [
            (particles(integers, integers), native),
            (particles(native), integers),
            (particles(native, integers, words=6), native),
            (particles(native, integers, steps=1), native),
            ("", native),
        ]:
            with self.subTest(log=log):
                self.found(ci.particles(log), missing)

    def test_parity_needs_both_scenes_at_the_size_of_the_job(self):
        pole, shore = ci.SCENES
        self.assertEqual(ci.parity(report(pole, shore)), [])
        for text, reason in [
            (report(pole), f"0 results instead of 1 for the scene {shore}"),
            (report(shore, shore), f"0 results instead of 1 for the scene {pole}"),
            (report(), f"for the scene {pole}"),
            (report(pole, shore, passed=False), f"{shore} did not pass"),
            (report(pole, shore, width=320, height=180), "width is 320 instead of 640"),
            (report(pole, shore, height=180), "height is 180 instead of 360"),
            (report(pole, shore, samples=4), "samples is 4 instead of 1"),
        ]:
            with self.subTest(reason=reason):
                self.found(ci.parity(text), reason)

    def test_the_command_line(self):
        with tempfile.TemporaryDirectory() as folder:
            log, broken = Path(folder, "log.txt"), Path(folder, "broken.json")
            log.write_text(particles(*ci.ARITHMETIC), encoding="utf-8")
            broken.write_text('{"pass": true}', encoding="utf-8")
            for args, code in [
                (["particles", str(log)], 0),
                (["tests", "gpu", str(log)], 1),
                (["tests", "others", str(log)], 1),
                (["refused", "lib", str(log)], 1),
                (["parity", str(log)], 1),
                (["parity", str(broken)], 1),
                (["particles", str(Path(folder, "missing"))], 1),
                (["tests", "lib", str(log)], 2),
                (["refused", "others", str(log)], 2),
                (["tests", str(log)], 2),
                (["other"], 2),
                ([], 2),
            ]:
                with self.subTest(args=args[:2]):
                    text = io.StringIO()
                    with contextlib.redirect_stdout(text), contextlib.redirect_stderr(text):
                        self.assertEqual(ci.main(args), code, text.getvalue())

    def test_the_names_are_those_of_the_code(self):
        # A renamed or added test would otherwise only show up in CI.
        def source(*paths):
            return "".join((ROOT / path).read_text(encoding="utf-8") for path in paths)

        for suite in ["gpu", "gpu_render"]:
            found = re.findall(r"^#\[test\]\nfn (\w+)\(", source(f"tests/{suite}.rs"), re.M)
            self.assertEqual(sorted(found), sorted(ci.NEEDS_ADAPTER[suite]), suite)
        code = {
            "lib": source("src/gpu.rs", "src/gpu/render.rs"),
            "bins": source("src/main.rs", "src/machine.rs"),
            "cli": source("tests/cli.rs"),
            "cli_json": source("tests/cli_json.rs"),
        }
        for target, text in code.items():
            for name in (*ci.NEEDS_ADAPTER.get(target, ()), *ci.WITHOUT_ADAPTER.get(target, ())):
                self.assertIn(f"fn {name.rsplit('::', 1)[-1]}()", text, name)
        # The tests of a module are in its file or in tests.rs of its directory.
        ignored = []
        for path in (ROOT / "src").rglob("*.rs"):
            parts = path.relative_to(ROOT / "src").with_suffix("").parts
            module = "::".join(parts[:-1] if parts[-1] == "tests" else parts)
            ignored += [f"{module}::tests::{function}" for function in
                        re.findall(r"#\[ignore[^\n]*\]\n\s*fn (\w+)\(", source(path))]
        self.assertEqual(sorted(ignored), sorted(ci.MAY_BE_IGNORED))
        listed = [*ci.NEEDS_ADAPTER["gpu"], *ci.NEEDS_ADAPTER["gpu_render"]]
        self.assertEqual([name for name in ci.COMPARED if name not in listed], [])
        for arithmetic in ci.ARITHMETIC:
            self.assertIn(f'"{arithmetic}"', source("examples/gpu_particles.rs"))


if __name__ == "__main__":
    unittest.main()
