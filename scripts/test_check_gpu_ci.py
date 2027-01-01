"""Tests of the checks of the GPU job, and of the names they share with the code."""
import contextlib
import importlib.util
import io
import json
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("check_gpu_ci", ROOT / "scripts/check_gpu_ci.py")
ci = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ci)


def result(passed, failed=0, ignored=0, filtered=0):
    return (f"test result: {'FAILED' if failed else 'ok'}. {passed} passed; {failed} failed; "
            f"{ignored} ignored; 0 measured; {filtered} filtered out; finished in 1.00s\n")


def run(suite, compared, **counts):
    line = "testing llvmpipe\ncompared sunset_pole_clouds with the CPU: {}\n"
    return line * compared + result(counts.pop("passed", ci.SUITES[suite][0]), **counts)


def refusals(names, passed=(), message=ci.NO_ADAPTER):
    log = "".join(f"test {name} ... ok\n" for name in passed)
    log += "\nfailures:\n\n"
    for name in names:
        log += (f"---- {name} stdout ----\n\nthread '{name}' panicked at tests/x.rs:1:9:\n"
                f"{message}\nnote: run with `RUST_BACKTRACE=1`\n\n")
    log += "\nfailures:\n" + "".join(f"    {name}\n" for name in names) + "\n"
    return log + result(len(passed), failed=len(names))


def particles(*modes, words=ci.PARTICLE_WORDS):
    return "".join(f"compared {words} words of {mode} GPU state with the CPU: equal\n"
                   for mode in modes)


def report(*scenes, passed=True):
    rows = [{"scene": scene, "pass": passed} for scene in scenes]
    return json.dumps({"scenes": rows, "pass": passed})


class Tests(unittest.TestCase):
    def found(self, problems, *parts):
        text = "\n".join(problems)
        for part in parts:
            self.assertIn(part, text)

    def test_complete_test_runs_pass(self):
        for suite, (_, compared) in ci.SUITES.items():
            with self.subTest(suite):
                self.assertEqual(ci.tests(suite, run(suite, compared)), [])

    def test_ignored_removed_and_silent_tests_fail(self):
        tests, compared = ci.SUITES["gpu_render"]
        for reason, log in [
            ("1 tests are ignored", run("gpu_render", compared, passed=tests - 1, ignored=1)),
            ("are filtered out", run("gpu_render", compared, filtered=2)),
            (f"{tests - 1} tests passed", run("gpu_render", compared, passed=tests - 1)),
            ("1 tests failed", run("gpu_render", compared, failed=1)),
            (f"{compared - 1} comparisons", run("gpu_render", compared - 1)),
            ("0 comparisons", result(tests)),
            (ci.ONE_RESULT, "compared x with the CPU\n" * compared),
            (ci.ONE_RESULT, run("gpu_render", compared) + result(1)),
        ]:
            with self.subTest(reason):
                self.found(ci.tests("gpu_render", log), reason)

    def test_refusals_pass(self):
        for target in ["gpu", "gpu_render"]:
            with self.subTest(target):
                names = [f"test_{i}" for i in range(ci.SUITES[target][0])]
                self.assertEqual(ci.refused(target, refusals(names)), [])
        for target, name in ci.NEEDS_ADAPTER.items():
            with self.subTest(target):
                log = refusals([name], passed=["a_test_without_a_gpu"])
                self.assertEqual(ci.refused(target, log), [])

    def test_a_test_that_passes_without_an_adapter_fails(self):
        names = [f"test_{i}" for i in range(ci.SUITES["gpu"][0])]
        self.found(ci.refused("gpu", refusals(names[1:], passed=names[:1])),
                   "1 tests passed without an adapter: test_0", "12 tests failed")
        self.found(ci.refused("gpu", refusals(names, passed=["added"])), "adapter: added")
        self.found(ci.refused("gpu", refusals(names, message="index out of bounds")),
                   "test_0 failed for another reason")
        self.found(ci.refused("gpu", result(len(names))), "13 tests passed")
        self.found(ci.refused("gpu", "error: could not compile\n"), ci.ONE_RESULT)
        for target, name in ci.NEEDS_ADAPTER.items():
            with self.subTest(target):
                # Another test of the same program refuses, but not the one that has to.
                log = refusals(["another"], passed=[name])
                self.found(ci.refused(target, log), f"{name} did not fail")

    def test_particles_need_both_kinds_of_arithmetic(self):
        native, integers = ci.ARITHMETIC
        self.assertEqual(ci.particles(particles(native, integers)), [])
        for log, missing in [
            (particles(integers, integers), native),
            (particles(native), integers),
            (particles(native, integers, words=6), native),
            ("", native),
        ]:
            with self.subTest(log=log):
                self.found(ci.particles(log), missing)

    def test_parity_needs_both_scenes(self):
        pole, shore = ci.SCENES
        self.assertEqual(ci.parity(report(pole, shore)), [])
        for text, reason in [
            (report(pole), f"0 results instead of 1 for the scene {shore}"),
            (report(shore, shore), f"0 results instead of 1 for the scene {pole}"),
            (report(), f"for the scene {pole}"),
            (report(pole, shore, passed=False), f"{shore} did not pass"),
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
                (["parity", str(log)], 1),
                (["parity", str(broken)], 1),
                (["particles", str(Path(folder, "missing"))], 1),
                (["tests", "lib", str(log)], 2),
                (["tests", str(log)], 2),
                (["other"], 2),
                ([], 2),
            ]:
                with self.subTest(args=args[:2]):
                    output = io.StringIO()
                    with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                        self.assertEqual(ci.main(args), code, output.getvalue())

    def test_the_names_are_those_of_the_code(self):
        # A renamed test, scene or line would otherwise only show up in CI.
        def source(path):
            return (ROOT / path).read_text(encoding="utf-8")

        self.assertIn(f"fn {ci.NEEDS_ADAPTER['lib'].rsplit('::', 1)[1]}()",
                      source("src/gpu/render.rs"))
        self.assertIn(f"fn {ci.NEEDS_ADAPTER['cli']}()", source("tests/cli.rs"))
        for suite, (tests, _) in ci.SUITES.items():
            self.assertGreaterEqual(source(f"tests/{suite}.rs").count("#[test]"), tests, suite)
        for arithmetic in ci.ARITHMETIC:
            self.assertIn(f'"{arithmetic}"', source("examples/gpu_particles.rs"))


if __name__ == "__main__":
    unittest.main()
