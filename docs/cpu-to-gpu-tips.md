English | [日本語](cpu-to-gpu-tips.ja.md) | [简体中文](cpu-to-gpu-tips.zh-CN.md) | [Back to the guide](guide.md#preview-the-built-in-scenes-on-the-gpu)

# Tips for moving a scene from CPU to GPU

This page helps you decide whether to move a CPU scene to the GPU, port it together with an AI agent, and check for yourself that the port is correct. It is based on the records of a real port: "Mirror Hall", a film of 13.5 seconds (324 frames).

> [!IMPORTANT]
> The GPU numbers on this page come from **a dedicated renderer written for Mirror Hall**. They are not the speed of `render --gpu` in symplect3d. `render --gpu` and `parity` cover only the two built-in scenes, and your own scenes are drawn by the CPU. For the times of symplect3d itself, see the [table in the guide](guide.md#preview-the-built-in-scenes-on-the-gpu).

- [1. Is it worth moving?](#1-is-it-worth-moving)
- [2. Measured times and picture quality](#2-measured-times-and-picture-quality)
- [3. Steps of the port](#3-steps-of-the-port)
- [4. Check that the port is correct](#4-check-that-the-port-is-correct)
- [5. A request for an AI agent](#5-a-request-for-an-ai-agent)
- [6. Failures and fixes](#6-failures-and-fixes)
- [7. Results of asking local LLMs to port code](#7-results-of-asking-local-llms-to-port-code)
- [8. Use Colab for a short time](#8-use-colab-for-a-short-time)
- [9. What was checked](#9-what-was-checked)

## 1. Is it worth moving?

**It depends on how many more frames of the same scene you will draw.** A long film, or a scene that you will draw many times, is worth moving. For a few stills, staying on the CPU finishes sooner.

```text
frames to break even = time of the port (seconds) ÷ (CPU seconds per frame − GPU seconds per frame)
```

Round up. If you have more frames than this left to draw, you win back the time of the port. If the value in parentheses is zero or less, no number of frames pays off.

These examples use the times per frame of Mirror Hall. The CPU ran **2 threads of an M3 Pro**, not all of its cores.

| Time of the port | Full HD (23.75 s → 1.48 s) | 4K (81.2 s → 4.85 s) |
| --- | ---: | ---: |
| 22 minutes (Mirror Hall) | about 60 frames | about 18 frames |
| 3 hours (an assumed value) | about 485 frames | about 142 frames |

The Full HD times are means of 6 frames. The 4K times are means of frames 238 and 320 ([section 2](#2-measured-times-and-picture-quality)).

The 22 minutes are **the working time of an AI that had the source of the CPU version and an earlier GPU port of another film to follow**. They run from the first reading to the moment when the finished pictures agreed with the CPU version. They do not include the finishing tools, Colab or the preparation of the benchmark. Plan for much more in a first port.

Three points matter when you calculate this for your own scene.

- Measure the CPU with the number of threads that you will really use. If more threads make the CPU faster, you need more frames to break even.
- You do not know the GPU time before the port. The ratios below do not carry over to another scene, so move only the heaviest part first, time a few frames and estimate again.
- If you are still changing the shapes or the motion, port later. Otherwise you will have to keep changing both the CPU and the GPU version.

## 2. Measured times and picture quality

On 2027-01-01 the same 6 frames were timed with the same number of samples (8 to 20 per pixel) and the same number of reflections (up to 14). The frames differ in kind: a close-up, a view close to the floor, a fast zoom, a scene change and others.

### Time per frame

| Drawn on | Full HD, mean of 6 frames | 4K, mean of 6 frames |
| --- | ---: | ---: |
| CPU of the Mac (M3 Pro, **2 threads**) | 23.75 s | not measured |
| GPU of the Mac (M3 Pro, Metal) | 1.48 s | 5.11 s |
| GPU on Colab (Tesla T4, Vulkan) | 1.44 s | 4.63 s |

In Full HD the GPU of the Mac was 16.0 times as fast as 2 CPU threads.

In 4K only frames 238 and 320 were timed on the CPU. The ratio for 4K compares these same 2 frames. It cannot be combined with the means of 6 frames in the table above.

| 4K, the same 2 frames | Frame 238 | Frame 320 | Mean |
| --- | ---: | ---: | ---: |
| CPU of the Mac (2 threads) | 85.37 s | 77.10 s | 81.2 s |
| GPU of the Mac | 5.35 s | 4.35 s | 4.85 s |

For these 2 frames the GPU was 16.7 times as fast. The GPU times are those of the same 2 frames in the render of the whole film.

**Conditions**

- The CPU was limited to 2 threads at a low priority (`nice` 15). **It was not measured with all cores, so this is not a comparison with the best speed of the CPU.**
- A browser was using about one CPU core of the Mac, so the machine was not quiet. The 2 CPU frames in 4K also overlapped with the finishing work of another film.
- The GPU times are means of 2 runs in Full HD and single runs in 4K. The driver of the T4 was 580.82.07.
- The tables leave out the start of the program, the preparation of the scene and file transfers. The preparation took about 4 seconds on the GPU of the Mac.

All 324 frames in 4K took 27 minutes 30 seconds on the GPU of the Mac. This covers 322 frames, because 2 had been drawn before, and includes the start and the saving of the PNG files. Checking every frame and encoding took 2 minutes 38 seconds. The whole film was not drawn on the T4.

The M3 Pro and the T4 took similar times for this scene. The benefit of Colab was less its speed than that the Mac stayed free.

### Difference from the CPU version

The pictures were compared pixel by pixel with pictures that the CPU drew at the same size. Color values run from 0 to 255.

| Compared pictures | Identical pixels | Pixels that differ by more than 8 (per frame) | Largest difference | PSNR |
| --- | ---: | ---: | ---: | ---: |
| GPU of the Mac, Full HD, 6 frames | 99.893–99.954% | 4–17 | 117 | 70.2–77.7 dB |
| T4, Full HD, 6 frames | 99.780–99.917% | 9–30 | 72 | 70.9 dB or more |
| GPU of the Mac, 4K, 4 frames | 99.909–99.939% | 29–51 | 170 | 71.1–75.7 dB |
| T4, 4K, 1 frame | 99.832% | 96 | 103 | 71.9 dB |

In the few frames viewed side by side, no difference was visible. The largest difference is probably high because a ray that grazes the edge of an object can hit it in one version and miss it in the other. The cause was not traced for each pixel. Do not judge by the largest value alone. Look at how many pixels differ strongly, and where they are.

## 3. Steps of the port

Mirror Hall was ported in this order.

1. **Keep the CPU version as the correct answer.** Copy its source, record the hashes and do not change it during the port. If the reference moves, you can no longer trace a difference to its cause.
2. **Write shapes and motion into tables.** Let the CPU program calculate the shapes, the motion, the camera and the scene changes, and save the numbers of every frame to a file. The GPU side reads the tables and calculates only the tracing of rays, the reflections and the look of the surfaces. The calculation of the shapes is not rewritten, so there is less room for them to drift.
3. **Compare values before they are averaged.** Draw 1 sample per pixel, and compare for each pixel the number of the last surface hit and the number of reflections. You see directly where the versions differ and how. In Mirror Hall, the surface differed in 18 and the number of reflections in 2 of the 1,382,400 pixels of 6 frames at 640×360.
4. **Compare small finished pictures.** Use 960×540 and the final number of samples. In Mirror Hall 99.916–99.965% of the pixels were identical.
5. **Go up to Full HD, then to 4K.** Choose a few frames that differ in kind and repeat the same comparison at each size.
6. **Show deliberate faults to the check.** Use a missing frame, a repeated frame, another moment, a shifted picture, brightness +2, blown-out highlights and a flicker of a single frame. Make sure that all of them fail, and that a correct picture passes.
7. **Draw the whole film and check every frame.** Save each frame as soon as it is finished, so that you can resume. Do not continue in a folder whose settings or shader have changed. At the end, also play the film to check its motion and sound. The AI that ported Mirror Hall looked at a contact sheet of all 324 frames and at 6 frames of the finished file. It did not play the film or listen to the sound. The project owner reviewed and approved the finished film.

Do not send long work to the GPU at once. In Mirror Hall each frame was split into tiles of 256×256 pixels, and the work was sent a few steps at a time.

The same WGSL compute shaders ran on the Mac (Metal) and on Colab (Vulkan). Mirror Hall used [wgpu-py](https://github.com/pygfx/wgpu-py) 0.31.0 for Python and no CUDA. To use compute shaders from Rust, see ["Run a kernel on the GPU" in the guide](guide.md#run-a-kernel-on-the-gpu).

## 4. Check that the port is correct

This script compares two PNG files of the same frame, one drawn by the CPU and one by the GPU. It first makes sure that a correct picture passes and that 3 deliberate faults fail. Only then does it make the real comparison. Save it as `compare_frames.py` in the folder `out` of the repository. Create the folder if it does not exist. Git ignores it.

```python
import sys

import cv2
import numpy as np

V = np.arange(256) / 255.0
LINEAR = np.where(V <= 0.04045, V / 12.92, ((V + 0.055) / 1.055) ** 2.4)


def shrink(image, size):
    # Average the amount of light, not the stored sRGB values.
    light = cv2.resize(LINEAR[image], size, interpolation=cv2.INTER_AREA)
    curve = 1.055 * np.maximum(light, 1e-9) ** (1 / 2.4) - 0.055
    coded = np.where(light <= 0.0031308, light * 12.92, curve)
    return np.rint(coded * 255).astype(np.uint8)


def compare(cpu, gpu):
    same_size = cpu.shape == gpu.shape
    if not same_size:
        gpu = shrink(gpu, (cpu.shape[1], cpu.shape[0]))
    diff = gpu.astype(np.int32) - cpu.astype(np.int32)
    worst = np.abs(diff).max(axis=2)
    mse = float((diff**2).mean())
    result = {
        "identical_percent": float((worst == 0).mean() * 100),
        "pixels_over_8": int((worst > 8).sum()),
        "largest_difference": int(worst.max()),
        "brightness_shift": float(diff.mean()),
        "psnr_db": float("inf") if mse == 0 else 10 * np.log10(255**2 / mse),
    }
    # Example limits. Settle yours before you look at the result.
    ok = abs(result["brightness_shift"]) <= 0.5
    if same_size:
        ok = ok and result["psnr_db"] >= 50
        ok = ok and result["pixels_over_8"] <= worst.size * 0.001
    return ok, result


def self_test(cpu):
    hole = cpu.copy()
    h, w = cpu.shape[:2]
    hole[h // 2 : h // 2 + h // 10, w // 2 : w // 2 + w // 10] = 0
    faults = {
        "shifted by 1 px": np.roll(cpu, 1, axis=1),
        "brighter by 2": np.clip(cpu.astype(int) + 2, 0, 255).astype(np.uint8),
        "missing block": hole,
    }
    assert compare(cpu, cpu)[0], "the same picture must pass"
    for name, picture in faults.items():
        assert not compare(cpu, picture)[0], f"not caught: {name}"
    board = np.indices((64, 64)).sum(axis=0) % 2 * 255
    board = np.repeat(board[:, :, None], 3, axis=2).astype(np.uint8)
    assert (shrink(board, (32, 32)) == 188).all(), "shrink must average light"


cpu, gpu = (cv2.imread(path, cv2.IMREAD_COLOR) for path in sys.argv[1:3])
if cpu is None or gpu is None:
    sys.exit("cannot read a picture")
self_test(cpu)
ok, result = compare(cpu, gpu)
for name, value in result.items():
    print(f"{name}: {value:.3f}" if isinstance(value, float) else f"{name}: {value}")
print("PASS" if ok else "FAIL")
sys.exit(not ok)
```

Try it on a built-in scene first. Run this from the root of the repository. You need a GPU that supports Metal, Vulkan or DirectX 12.

```bash
python3 -m venv out/venv
out/venv/bin/python -m pip install opencv-python-headless numpy
cargo build --release --features wgpu
./target/release/symplect3d render --scene shore --pass beauty --width 640 --height 360 --samples 4 --out out/cpu
./target/release/symplect3d render --gpu --scene shore --pass beauty --width 640 --height 360 --samples 4 --out out/gpu
out/venv/bin/python out/compare_frames.py out/cpu/beauty_0000.png out/gpu/beauty_0000.png
```

An M3 Pro gave this result. Another GPU or driver gives slightly different values.

```text
identical_percent: 99.726
pixels_over_8: 0
largest_difference: 1
brightness_shift: 0.000
psnr_db: 78.479
PASS
```

For your own scene, give the PNG files of your CPU and GPU versions to the last command.

- **A pass only shows that the pictures are close.** Check with your own eyes where the strongly different pixels gather, and how the film moves.
- **Judge the port with pictures of the same size.** If the sizes differ (keep the same aspect ratio), the script shrinks the GPU picture to the size of the CPU picture and checks only the mean brightness. `PASS` then does not show that the details agree. The self-test with the 3 deliberate faults also covers only pictures of the same size.
- If the self-test stops with `not caught`, this picture cannot reveal that fault. Avoid frames of nearly one color and choose one with many patterns and outlines.
- For the built-in scenes, [`parity`](guide.md#preview-the-built-in-scenes-on-the-gpu) also compares surface numbers and depth. The [GPU verification guide](gpu-verification.md) shows how to check your environment.

## 5. A request for an AI agent

Replace the parts in `[ ]` to suit your scene. This text was written for this page from the steps of Mirror Hall. **It has not been run from start to finish as it stands.**

```text
Port the scene in [location of the CPU source] so that wgpu compute shaders (WGSL) can draw it.
Do not use CUDA. Write it so that it runs on both Metal and Vulkan.

Goal: draw a film of [resolution] and [number of frames] in less time, with a picture that cannot be told from the CPU version.

Rules
- The CPU version is the correct answer. Do not change its source, and record its hashes before you start.
- Let the CPU program calculate the shapes, the motion, the camera and the scene changes, and write them into tables for each frame.
  On the GPU, calculate only the tracing of rays, the reflections and the look of the surfaces.
- Use the same number of samples and reflections as the CPU version.
- If only software rendering is found, stop without drawing.
- Split the work that is sent to the GPU into short pieces.

Steps (go on only when the step before agrees)
1. Choose 6 frames that differ in kind, and write down why you chose them.
2. With 1 sample per pixel, compare the last surface hit and the number of reflections with the CPU version, pixel by pixel.
3. Compare finished pictures of 960×540. Then compare Full HD and [final resolution].
4. Settle and write down the limits for steps 2 and 3 before you look at the results.
5. Show the check a correct picture and deliberate faults (missing, repeated, another moment, shifted, brightness +2, flicker of one frame),
   and make sure that only the correct one passes.
6. Time a few frames and calculate: frames to break even = seconds of the port ÷ (CPU seconds per frame − GPU seconds per frame).
   Report it with the expected time of the whole film, and wait for my answer before you draw the whole film.

When a check fails
- Before you loosen a limit, compare again at the same size and under the same conditions, and find out whether the port or the check is the cause.
- If 3 fixes for the same cause fail in a row, stop and report.

Report: tables of time and picture quality, the conditions (threads, what else was running), failures and fixes, and what is not verified.
Keep estimated values apart from measured ones.
```

For the basics of working with an agent, see [section 4 of the craft tips](craft-tips.md#4-working-with-a-coding-agent).

## 6. Failures and fixes

All of these really happened. "Torii" is another film, which was moved to the GPU before Mirror Hall.

### Checks

| Symptom | Cause | Fix |
| --- | --- | --- |
| 11 of the 324 frames in 4K failed with "brightness off by more than 0.5/255" (at most −0.56) | **The check shrank the pictures wrongly.** When it reduced 4K to 960×540, it averaged values that were already converted to sRGB. Borders between light and dark became darker than they are | It now goes back to amounts of light, averages them and converts to sRGB again. The limit stayed the same. All 324 frames passed, with a largest shift of +0.40 |
| The tool that graded answers rejected a correct answer in all 4,096 cases | The tool passed the arguments shifted by one position | The order was corrected. Correct answers then passed, and all 13 deliberately broken ones failed |
| A command that waited for the end of a render could never have noticed it | It looked for `f_0000.png`, but the files were called `f0000.png` | It was corrected after a look at the real names. First make sure that the condition you wait for returns a number other than 0 right now |

In the first row, a looser limit would have hidden the cause. It was found in this order.

1. The GPU also drew the frames at 960×540. Their mean brightness was within 0.0003/255 of the CPU version, so the port had not drifted.
2. The CPU drew 2 of the failed frames in 4K as well. The mean brightness differed by 0.0000, and 99.927% and 99.939% of the pixels were identical.
3. The only difference left was the way the check shrank the pictures.

A black and white checkerboard shows the effect clearly. Averaged as light it becomes 188, and averaged after the conversion about 128. The self-test in section 4 checks for this 188. The remaining +0.40 is thought to come from the curve that adjusts the brightness of the picture, which the check does not undo. This has not been verified.

### Port and rendering

| Symptom | Cause | Fix |
| --- | --- | --- |
| The build of the program that writes the tables stopped with `E0609` | The short variable names `a` and `b` were used again for other values | They were given separate names |
| The argument buffer of an indirect dispatch could not be bound as planned (noticed before the first run) | In wgpu, the buffer that holds the arguments of an indirect dispatch cannot be a write target of the same dispatch | This buffer was moved to a bind group of its own |
| The whole film was expected to take about 70 minutes but took 27 minutes 30 seconds | The estimate used times from a GPU that was shared with another render | Estimate from a few frames drawn under the real conditions |
| Torii: on Metal, placed objects disappeared without a warning | If the structures of the shapes were built in a separate submission, the structure of the placements lost its references to them (ray tracing feature of wgpu) | The structure of the placements is rebuilt for every frame, and an empty step that touches the shapes is put into the same submission |
| Torii: at sunrise the fog lit up for a single frame | Light through the gaps between moving leaves changed abruptly, because the calculation treated the sun as one point | The sun was treated as a disk and calculated from 12 directions |
| Torii: grain shimmered in shots with a still camera | The sample positions changed from frame to frame | All frames use the same pattern of samples |

The failures on Colab are in [section 8](#8-use-colab-for-a-short-time).

## 7. Results of asking local LLMs to port code

The task was to port 3 short functions from Rust to WGSL. `oval` calculates the outline of the head, `mouth` the shape of the mouth, and `edge` the light at the edge of a mirror. Two models received the same request, and their values were compared with the CPU version on the same 4,096 inputs. Up to 3 corrections were allowed, at temperature 0. Both ran in [Ollama](https://github.com/ollama/ollama) as versions quantized to 4 bits (Q4_K_M). The times in the table add up the first answer and all corrections.

| Model | `oval` | `mouth` | `edge` |
| --- | --- | --- | --- |
| Qwen2.5-Coder-14B-Instruct | **Pass** (2 corrections, 85 s) | Fail (3 corrections, 104 s) | Fail (3 corrections, 186 s) |
| Qwen3-14B | Fail (3 corrections, 531 s) | **Pass** (1 correction, 291 s) | **No answer** |

- **No answer is not the same as a fail.** The first attempt was cut off by our own limit of 900 seconds. A second attempt with a limit of 45 minutes stopped after about 2 minutes 20 seconds, because the Mac ran out of memory. It is not known whether it would have passed.
- The Mac (M3 Pro) has 18 GB of memory and was using 10 to 12 GB of swap. A machine with memory to spare may be faster.
- No first answer passed. Every fail was an error of WGSL syntax or types: method calls as in Rust such as `.max()` and `.sqrt()`, the ternary operator `?:`, a missing `return`, the order of the arguments of `select`, and calls of `hypot`, which WGSL does not have.
- Even the `oval` that passed still had a difference. When `p.z` is exactly 0, it swapped the front and back radius. The 4,096 inputs did not reveal it. It was found by reading the code. **Have a person or another model read how the code treats inputs at a boundary.**

The AI that did the port made 2 further corrections to the `oval` that passed, and put it into the shader only after the film was finished. **The finished film contains no code from a local LLM. The times and the picture quality in section 2, including those of the T4, also come from the shader before this change.** With the change, the 6 chosen frames had exactly the same pixels on the Mac.

One reason why 3 corrections were not enough is that the compiler returned only one error at a time. Ideas for a next attempt are to return all errors together and to add a table of matching Rust and WGSL expressions to the request. Their effect has not been verified.

## 8. Use Colab for a short time

Send only the files you need, bring the results back and return the machine. **This needs neither a connection to Google Drive nor a Google Cloud project.** The files on the machine are gone once it ends.

To work in the browser, follow the [Colab guide](../examples/colab/README.md) for the steps on the screen. Save the results to your computer from the file panel instead of Google Drive. At the end, disconnect and delete the runtime.

To work in a terminal, use Google's [google-colab-cli](https://github.com/googlecolab/google-colab-cli). It supports Linux and macOS, and version 0.8.1 needs Python 3.12 or later. You prepare two files yourself: `scene.zip` with the files to send, and `run.ipynb`, a notebook that draws and creates `/content/results.zip`. Do not call an automatic download to the browser in the notebook. `colab download` brings the results back.

Run the commands in 4 parts. First install the CLI and sign in.

```bash
python3.13 -m venv colab-venv
colab-venv/bin/python -m pip install google-colab-cli==0.8.1
export PATH="$PWD/colab-venv/bin:$PATH"
colab sessions
```

The first time, `colab sessions` shows a URL for the sign-in and waits. Open the URL in a browser, sign in, select the Colab item on the permission screen and paste the code you receive into the terminal. If the command ends without an error, draw and bring the results back.

```bash
colab new -s scene-port --gpu T4
colab upload -s scene-port scene.zip /content/scene.zip
colab exec -s scene-port --timeout 900 -f run.ipynb
colab download -s scene-port /content/results.zip results.zip
unzip -t results.zip
```

Make sure that the results open on your computer, and then stop the machine.

```bash
colab stop -s scene-port
colab sessions
```

Make sure that `colab sessions` no longer lists `scene-port`, and then sign out.

```bash
colab logout
```

- **Always run `colab stop` and `colab sessions`, even after an error.** If the machine has not stopped, run `colab stop` again. `colab logout` only removes the sign-in from your computer. It does not stop a running machine.
- `--timeout` is the number of seconds to wait without output. The default is 30, so raise it for long renders.
- Do not put personal data, keys or unneeded material into the zip file.
- The available GPUs and the limits of use change over time and differ between accounts.

Mirror Hall drew 6 frames twice in Full HD and once in 4K. It took 2 minutes 59 seconds from the start to the sign-out, including 8 seconds to send 33 MB, 15 seconds to prepare Vulkan and 25 seconds to bring back 160 MB.

| Symptom | Cause | Fix |
| --- | --- | --- |
| After an installation with Python 3.10 there is no `colab` command | Version 0.8.1 needs Python 3.12 or later | It was installed again with Python 3.13 |
| `colab sessions` stops with `401 Unauthorized` | The sign-in had allowed only the name and the mail address, not the control of Colab (`colaboratory`) | Sign in again and select the Colab item on the permission screen |
| Vulkan finds no GPU and falls back to software rendering (llvmpipe) | The Vulkan settings named `libGLX_nvidia.so.0` | With `libEGL_nvidia.so.0` the T4 could be used |

The sign-in screen also asks for access to all of Google Cloud (`cloud-platform`). These steps do not use Google Cloud, but it has not been verified that they run to the end without that permission.

The [notebook](../examples/colab/symplect3d_gpu_verify.ipynb) for symplect3d itself has a cell that prepares Vulkan automatically. See the [GPU verification guide](gpu-verification.md) for details.

## 9. What was checked

Checked on 2027-01-01.

| Item | Status |
| --- | --- |
| Times and picture quality in section 2 | Compared with the records of the measurement. They were not measured again for this page |
| Commands and script in section 4 | Run in a fresh clone on an M3 Pro (Metal) with symplect3d 0.6.0, OpenCV 5.1.0 and NumPy 2.2.6 |
| Request in section 5 | **Not run from start to finish** |
| Installation and command arguments in section 8 | Installed with Python 3.13 and checked with `--help` |
| The whole sequence in section 8 | For Mirror Hall, a script that also automated the cleanup ran the same `colab` commands (the one for the notebook also had `--env`, to skip the automatic download). **Not run in the exact form above** |
| Times with all CPU cores, or with nothing else running | **Not measured** |
| Playing the finished film and listening to it, by the AI that did the port | **Not done**. The project owner has reviewed and approved the film |
| All 324 frames on the T4, and the shader with the code of the local LLM on the T4 | **Not done** |
| Mirror Hall on a local machine with an NVIDIA GPU, on AMD or Intel GPUs, or with DirectX 12 | **Not done** |
