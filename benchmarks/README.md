# Benchmarks

`scripts/bench.py` times a release build, or two builds in turn, and fails if any run gives a different result. This page explains how to take the numbers and how to read them. `results/` holds recorded runs.

`modeling/` belongs to another benchmark, which compares an AI agent that models with symplect3d and with Blender. See [Modeling benchmark](../docs/modeling-benchmark.md).

## Take a measurement

```bash
cargo build --release --locked --bin symplect3d --example kernel_bench \
  --example thread_curtain --example ground_cloud --example shower_film
python3 scripts/bench.py --threads 1 2 4 --runs 10 --noise     # both built-in scenes
python3 scripts/bench.py --kernels --threads 1 4 --noise       # nine simulations
python3 scripts/bench.py --examples --threads 1 4 --noise      # three heavy examples
```

The script needs Python 3.9 or later and only the standard library. Close other programs before you take numbers that you want to keep.

- Names after `--scenes`, `--kernels` or `--examples` select some of them, for example `--kernels cloth sea`.
- `--frames 0 420`, `--sizes 1280x720 3840x2160` and `--samples 1 4` take several values. The script runs every combination.
- `--noise` runs one build a second time under the name `same`. The difference between the two shows how much the machine varies.
- `--json FILE` and `--csv FILE` save the results.

## Compare two commits

Build the older commit in a directory of its own. If it lacks `examples/kernel_bench.rs`, copy the current file there. It builds if that commit has all the simulations.

```bash
git worktree add ../older COMMIT
cp examples/kernel_bench.rs ../older/examples/
(cd ../older && cargo build --release --locked --bin symplect3d --example kernel_bench \
  --example thread_curtain --example ground_cloud --example shower_film)
python3 scripts/bench.py --baseline ../older/target/release/symplect3d \
  --threads 1 4 --runs 10 --noise
```

The builds take turns and swap their order after each round, so a drifting load affects both. `--noise` prints one line for each build that is compared with the first:

```text
snow_shore_macro     4 threads  same      against current:  time +0.44% [-0.11, +0.74]  CPU -0.00% [-0.22, +0.12]  cycles -0.04%  instructions +0.00%
```

Each number compares a run with the run of the first build in the same round. It is the median over all rounds, and the brackets hold the middle half of them.

If a result changes, the script prints `RESULT CHANGED` or the names of the files that differ and exits with code 1. A kernel or an example that only one build has is listed as `only in` that build and is not a failure.

## What is timed

| Option | Runs | Time |
| --- | --- | --- |
| `--scenes` | `symplect3d render --pass both` | the render, without QA and PNG files |
| `--kernels` | one simulation of `examples/kernel_bench.rs` | the median step, without the preparation |
| `--examples` | `thread_curtain` (rays that pass thin threads), `ground_cloud` (light in a volume), `shower_film` (ten frames of flowing liquids and one picture) | the render, in whole milliseconds for `ground_cloud` |

CPU time, instructions and cycles are those of the whole process, with everything that the time leaves out.

| Kernel | Setup | One step |
| --- | --- | --- |
| `cloth` | a silk sheet of 256×256 vertices falls onto a ball in a gusty wind | 1/30 s |
| `strands` | 1,000 woollen threads of 49 vertices hang from a rod and blow against a ball | 1/30 s |
| `leaves` | 5,000 maple leaves blow past a pole in a storm | 1/30 s |
| `film` | two jets of water run down 36×72 mm of uneven skin, 72×144 cells | 1/30 s |
| `particles` | 100,000 snowflakes in a turbulent wind | 1/60 s |
| `fluid` | a powder avalanche runs down a slope, 96×40×24 cells | 1/20 s |
| `rigid` | 100 bricks fall in a heap, always on one thread | 1/960 s |
| `sea` | an open sea, 512×512 and 128×128 texels | the height and slope maps at one time |
| `medium` | a bank of dust under a turning sun, 64×16×64 cells | the optical depth of every cell and 192×108 rays |

The hash of a kernel covers the raw bits of its final state and must be the same at every thread count. It depends on the setup and on the number of steps, so add a new kernel instead of changing one.

## Read the numbers

- Compare only runs from the same machine with the same number of threads, and time both builds in one run of the script. Two recordings of the same build, 20 minutes apart, differed by up to 7% in the render time and 5% in the CPU time. Within one recording, `same` stayed within 1% in the CPU time.
- Trust CPU time and cycles before the elapsed time. Other programs disturb them less, above all with many threads.
- A change is real only if it is larger than that of `same`. Below about 2% be careful even then. An edit can change how the compiler treats code that it does not touch, which once cost the other scene 2% ([#11](https://github.com/tuzuminami/symplect3d/pull/11)). So time both scenes.
- More threads can cost more CPU time for the same instructions, because the slower cores of a processor join in. On the M3 Pro below, which has five fast and six slow cores, 11 threads take 42–47% more CPU time than five.
- Instructions and cycles come from macOS itself, and on Linux from `perf` if it is installed and allowed to count. Otherwise they are left out.

## Files

The JSON report has these fields:

| Field | Content |
| --- | --- |
| `runs`, `width`, `height`, `frame`, `samples` | settings. One that takes several values is only in the rows |
| `identical`, `sha256` | whether all runs agree, and the hashes of the files and states |
| `results` | one row per case, thread count and build: median, minimum, mean and quartiles of the time (`…_ms`) and the CPU time (`…_cpu_ms`), median time of the whole process, median instructions and cycles. Kernels also have the updates per second |
| `differences` | median and quartiles of the change against the first build, in percent |
| `only_in` | cases that only one build has |
| `commits`, `environment` | commits as given with `--commit` and `--baseline-commit`, processor, cores, system, `rustc` on the `PATH`, and the load average before and after |

The CSV has one line per run. A cell is empty if it does not apply or could not be measured. Neither file contains the name of the host, the name of the user or a path.

## Measure on GitHub

The workflow `Benchmark` compares two commits on Linux, on x86-64 and on ARM64. Push a branch named `bench/…`, or start the workflow by hand from the Actions tab. By default it compares the branch with the commit where it left `main`. A run that you start by hand can compare any two commits, for example a release with `main`. What the older one lacks is not compared. The summary of each job shows the tables. Its artifact holds the JSON and CSV files and the Callgrind profiles.

Those machines are shared, so read every change next to `same`. Callgrind counts the instructions of a small render, and its counts hardly change from run to run. They are the better guide to small differences, but they say nothing about the time. The cache and branch misses in its table come from a simulated processor.

## Recorded results

Apple M3 Pro with 11 cores, macOS 27.2.1, `rustc 1.99.1`, commit `145e664`, frame 0 with one sample unless noted. All times are medians in ms.

Render at 640×360 by number of threads:

| Scene | 1 | 2 | 4 | 5 | 8 | 11 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `sunset_pole_clouds` | 111.6 | 57.3 | 29.6 | 24.2 | 19.8 | 17.4 |
| `snow_shore_macro` | 253.9 | 147.4 | 67.7 | 57.1 | 45.8 | 41.3 |

CPU time of the same runs:

| Scene | 1 | 2 | 4 | 5 | 8 | 11 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `sunset_pole_clouds` | 117 | 119 | 122 | 124 | 159 | 183 |
| `snow_shore_macro` | 260 | 264 | 272 | 283 | 357 | 402 |

Render with 11 threads:

| Scene | 1920×1080 | 1920×1080, 4 samples | 3840×2160 | 2160×3840 |
| --- | ---: | ---: | ---: | ---: |
| `sunset_pole_clouds` | 145 | 505 | 549 | 796 |
| `snow_shore_macro` | 336 | 1247 | 1288 | 1244 |

One step of each kernel by number of threads, and the highest rate:

| Kernel | 1 | 2 | 4 | 8 | 11 | Highest rate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `cloth` | 26.70 | 14.70 | 8.36 | 7.67 | 7.89 | 8.54 M vertices/s |
| `strands` | 11.80 | 6.09 | 3.16 | 2.34 | 1.93 | 25.5 M vertices/s |
| `leaves` | 19.56 | 10.11 | 5.22 | 3.41 | 2.95 | 1.7 M leaves/s |
| `film` | 15.06 | 8.22 | 7.96 | 12.73 | 15.65 | 1.3 M cells/s |
| `particles` | 6.77 | 3.47 | 1.82 | 1.32 | 1.19 | 84.1 M particles/s |
| `fluid` | 39.65 | 21.80 | 12.08 | 9.72 | 10.33 | 9.48 M cells/s |
| `rigid` | 0.69 | 0.68 | 0.67 | 0.67 | 0.67 | 0.149 M bodies/s |
| `sea` | 11.14 | 6.54 | 4.28 | 3.86 | 3.68 | 75.7 M texels/s |
| `medium` | 41.14 | 21.04 | 10.96 | 7.53 | 6.78 | 3.06 M rays/s |

At these sizes `film` is fastest with 4 threads and `fluid` with 8 threads. The remaining cores cost them more than they add.

Render of the heavy examples at 640×360 by number of threads:

| Example | 1 | 11 |
| --- | ---: | ---: |
| `thread_curtain` | 849 | 126 |
| `ground_cloud` | 294 | 46 |
| `shower_film` | 462 | 66 |

These commands recorded the files. `--noise` is why every row appears twice in them.

```bash
record() {
  name=benchmarks/results/m3-pro-145e664-$1
  shift
  python3 scripts/bench.py "$@" --noise --commit 145e664 --json $name.json --csv $name.csv
}
record scenes --threads 1 2 4 5 8 11 --runs 10
record frames --frames 0 120 240 420 630 899 --threads 1 --runs 10
record hd --sizes 1920x1080 --samples 1 4 --threads 11 --runs 10
record uhd --sizes 3840x2160 2160x3840 --threads 11 --runs 5
record kernels-1 --kernels cloth strands leaves film particles --threads 1 2 4 8 11 --runs 5
record kernels-2 --kernels fluid rigid sea medium --threads 1 2 4 8 11 --runs 5
record examples --examples --threads 1 11 --runs 5
```
