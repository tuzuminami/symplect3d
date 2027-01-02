#!/usr/bin/env python3
"""Check what ran in the GPU job of Checks, so that a comparison that did not run fails it.

A cargo test run also passes when a test is ignored or removed, and a program that makes one
comparison of two exits with 0. So this names the tests and the conditions of the comparisons,
and looks for each of them in the output.

    check_gpu_ci.py tests gpu|gpu_render|others LOG      stdout of cargo test --show-output
    check_gpu_ci.py refused gpu|gpu_render|lib|cli LOG   stdout of cargo test without an adapter
    check_gpu_ci.py particles LOG                        stdout of examples/gpu_particles
    check_gpu_ci.py parity REPORT                        JSON of symplect3d parity
"""
import json
import re
import sys
from pathlib import Path

# The tests that need an adapter. Without one each of them has to fail for that reason. For
# tests/gpu.rs and tests/gpu_render.rs these are all of their tests.
NEEDS_ADAPTER = {
    "gpu": (
        "a_failed_step_names_the_first_item_and_keeps_the_particles",
        "a_kernel_cannot_launch_on_another_device_of_the_same_adapter",
        "a_native_kernel_that_ignores_doubtful_results_is_rejected",
        "arithmetic_is_exactly_rounded_for_every_kind_of_operand",
        "custom_kernels_chain_passes_and_report_bad_source",
        "drivers_cannot_fuse_or_reorder_native_operations",
        "launch_checks_pass_sizes_and_orders_rejections_by_pass_then_item",
        "native_arithmetic_is_recognized_in_any_module_that_holds_it",
        "noise_matches_the_cpu_at_every_magnitude",
        "only_doubtful_items_run_again_in_every_pass",
        "operands_that_could_overflow_never_reach_native_arithmetic",
        "particles_match_the_cpu_bit_for_bit_after_many_steps",
        "scaled_integers_round_once_and_negation_canonicalizes_nan",
    ),
    "gpu_render": (
        "a_refused_render_leaves_the_gpu_usable",
        "a_region_has_the_pixels_of_the_whole_frame",
        "both_scenes_match_the_cpu_over_time_and_with_more_samples",
        "changes_to_the_public_fields_of_the_scenes_reach_the_shader",
        "the_supported_options_work_as_on_the_cpu",
        "waves_with_a_large_phase_match_the_cpu",
    ),
    "lib": (
        "gpu::render::tests::the_shader_rounds_waves_like_the_cpu_across_powers_of_two",
        "gpu::tests::the_built_in_kernels_are_native_where_the_gpu_is",
    ),
    "cli": (
        "the_gpu_renders_files_and_reports_its_distance_from_the_cpu",
        "the_gpu_writes_a_parity_report_without_private_names",
    ),
}
# Further tests of the GPU code that have to run. They pass without an adapter.
WITHOUT_ADAPTER = {
    "bins": (
        "machine::tests::every_timed_picture_of_the_gpu_has_to_be_close_to_the_cpu",
        "machine::tests::the_reference_of_the_gpu_has_to_repeat_its_bits",
        "tests::software_adapters_are_taken_only_on_request",
    ),
    "cli": (
        "a_missing_gpu_is_an_error_and_never_a_render_on_the_cpu",
        "more_samples_than_the_gpu_takes_are_refused_before_anything_starts",
        "the_switch_for_software_adapters_needs_the_gpu",
    ),
    "cli_json": ("info_describes_the_program_and_the_computer",),
}
# The only tests that may be ignored: long ones and measurements of time that need no GPU.
MAY_BE_IGNORED = (
    "color::tests::the_polynomial_stays_within_its_error_for_every_f32",
    "fluid::tests::the_pressure_converges_on_large_grids",
    "heightmap::tests::conditions_of_the_issue",
    "math::portable::tests::lanes_have_the_bits_of_the_scalar_functions_for_every_number",
    "solid::tests::many_close_places_follow_the_laws_of_sets",
    "solid::tests::measure_pruning",
)
# The comparisons with the CPU that a test reports on the one adapter of lavapipe.
COMPARED = {
    "particles_match_the_cpu_bit_for_bit_after_many_steps": 2,
    "both_scenes_match_the_cpu_over_time_and_with_more_samples": 8,
    "changes_to_the_public_fields_of_the_scenes_reach_the_shader": 3,
    "the_supported_options_work_as_on_the_cpu": 4,
    "waves_with_a_large_phase_match_the_cpu": 5,
}
NO_ADAPTER = "no GPU adapter found"
SCENES = ("sunset_pole_clouds", "snow_shore_macro")
# The conditions of the commands in Checks. Change them together.
PICTURE = {"width": 640, "height": 360, "samples": 1}
ARITHMETIC = ("native f32", "integers only")
# 20,000 particles, each with a position and a velocity.
PARTICLE_WORDS = 120_000
PARTICLE_STEPS = 20

STATUS = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)\b",
                    re.MULTILINE)
OUTPUT = re.compile(r"^---- (\S+) stdout ----$(.*?)(?=^---- |^successes:$|^failures:$)",
                    re.MULTILINE | re.DOTALL)
FILTERED = re.compile(r"^test result: .*; (\d+) filtered out;", re.MULTILINE)


def tests(target, log):
    if target in NEEDS_ADAPTER:
        required = NEEDS_ADAPTER[target]
    else:
        required = [*NEEDS_ADAPTER["lib"], *NEEDS_ADAPTER["cli"],
                    *(name for names in WITHOUT_ADAPTER.values() for name in names)]
    ran = set(STATUS.findall(log))
    problems = [f"{name} did not run and pass" for name in required if (name, "ok") not in ran]
    problems += [f"{name} failed" for name, status in sorted(ran) if status == "FAILED"]
    problems += [f"{name} is ignored" for name, status in sorted(ran)
                 if status == "ignored" and name not in MAY_BE_IGNORED]
    if any(map(int, FILTERED.findall(log))):
        problems.append("tests are filtered out")
    output = dict(OUTPUT.findall(log))
    for name in required:
        least = COMPARED.get(name, 0)
        count = len(re.findall(r"^compared .+ with the CPU", output.get(name, ""), re.MULTILINE))
        if count < least:
            problems.append(f"{name}: {count} comparisons with the CPU, "
                            f"at least {least} are expected")
    return problems


def refused(target, log):
    ran = set(STATUS.findall(log))
    failures = dict(OUTPUT.findall(log))
    expected = NEEDS_ADAPTER[target]
    problems = []
    for name in expected:
        if (name, "FAILED") not in ran:
            problems.append(f"{name} did not fail without an adapter")
        elif NO_ADAPTER not in failures.get(name, ""):
            problems.append(f"{name} failed for another reason than '{NO_ADAPTER}'")
    problems += [f"{name} failed, but is not listed as a test that needs an adapter"
                 for name, status in sorted(ran) if status == "FAILED" and name not in expected]
    problems += [f"{name} is ignored" for name, status in sorted(ran) if status == "ignored"]
    problems += [f"{name} did not run and pass" for name in WITHOUT_ADAPTER.get(target, ())
                 if (name, "ok") not in ran]
    # In the two GPU test files nothing may pass.
    if target.startswith("gpu"):
        problems += [f"{name} passed without an adapter"
                     for name, status in sorted(ran) if status == "ok"]
    return problems


def particles(log):
    problems = []
    for arithmetic in ARITHMETIC:
        line = (f"compared {PARTICLE_WORDS} words of {arithmetic} GPU state after "
                f"{PARTICLE_STEPS} steps with the CPU: equal")
        count = log.splitlines().count(line)
        if count != 1:
            problems.append(f"{count} lines instead of 1: {line}")
    return problems


def parity(text):
    report = json.loads(text)
    rows = report["scenes"]
    problems = [f"{key} is {report[key]} instead of {value}"
                for key, value in PICTURE.items() if report[key] != value]
    for scene in SCENES:
        count = sum(row["scene"] == scene for row in rows)
        if count != 1:
            problems.append(f"{count} results instead of 1 for the scene {scene}")
    problems += [f"{row['scene']} did not pass" for row in rows if row["pass"] is not True]
    if report["pass"] is not True:
        problems.append("the report did not pass")
    return problems


# The arguments of each command before the file.
COMMANDS = {"tests": (tests, ("gpu", "gpu_render", "others")),
            "refused": (refused, tuple(NEEDS_ADAPTER)),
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
