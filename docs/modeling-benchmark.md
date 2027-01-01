# Modeling benchmark

[日本語](modeling-benchmark.ja.md) | [简体中文](modeling-benchmark.zh-CN.md)

This benchmark asks one question: does the same AI agent reach a given shape sooner, with fewer tokens and fewer revisions, when it writes scene text for symplect3d than when it drives Blender through Python, without a worse picture? The rules below were written before the first run. They are made so that symplect3d can lose.

**State:** the tasks, the checks, the harness and the rules exist. The Blender arm runs. The symplect3d arm is **not measured**, because symplect3d has no scene text yet ([#189](https://github.com/tuzuminami/symplect3d/issues/189), [#190](https://github.com/tuzuminami/symplect3d/issues/190), [#191](https://github.com/tuzuminami/symplect3d/issues/191)). No benchmark task has been run, so there is no result.

| Part | Place |
|---|---|
| Runs, records, speed | `scripts/model_bench.py` |
| Blind packet, judgement, hidden tasks | `scripts/model_judge.py` |
| Checks and reference views | `scripts/model_geometry.py` |
| Start and measurement of both engines | `scripts/model_engine.py` |
| Tasks, rules, prompts, adapter of the baseline | `benchmarks/modeling/` |

## Run it

It needs macOS (the engines are confined with `sandbox-exec`), Python 3.10 or later with the OpenCV and NumPy versions of the Checks workflow, Claude Code and Blender. The tests need neither an agent nor Blender and run on Linux too.

```bash
# Practice: one very simple task that is never judged.
python3 scripts/model_bench.py plan out/modeling/practice \
  --tasks benchmarks/modeling/tasks/practice_step_block.json --repeats 1
python3 scripts/model_bench.py run out/modeling/practice
python3 scripts/model_bench.py status out/modeling/practice

# Evaluate the submitted scene again and compare meshes and pictures.
python3 scripts/model_bench.py replay out/modeling/practice practice_step_block-blender-1
```

A run calls a paid model. `run` continues where it stopped. Name the built program with `--symplect3d` once that arm exists. A campaign of `benchmark` tasks is refused if one of the public tasks is missing or changed, if a hidden task has no published commitment, if the number of repeats differs from the rules, or if the guide or the speed scene of either arm is missing.

Keep campaigns under the ignored `out/`. Publish a result only after the owner has reviewed it.

## Tasks

| Task | What it tests |
|---|---|
| `sf_housing` | exact sizes, chamfers, recessed bolts, a cut-out |
| `stone_stair_doorway` | repeated blocks, an arch along a curve, worn edges |
| `weathered_rock` | a natural form within limits, cracks, chipped faces |
| `riveted_plate` | dents, seams, rivets, rust streaks |
| `practice_step_block` | nothing. It shows that the harness works |

Every task file holds the specification, the limits, the fixed cameras, the scripted conditions and what the owner judges. The reference views are drawn from the numbers in the file. No external picture, model or texture is used, and no task shows a person.

The limits are the same for both arms and all tasks: 3600 s of work, 400,000 fresh tokens and 30 revisions.

## Checks

Both engines hand over the same evidence, and the checks see nothing else: one closed triangle mesh per named object, and pictures of fixed cameras.

- **Dimensions:** extents, gaps, positions, and even steps on an arc, within the tolerance of the task.
- **Grounding and contact:** the lowest point of an object, and the top of what it stands on.
- **Intersections:** how deep two objects enter each other. An object that is not a closed solid fails.
- **Solids:** how much of a given box is filled, for cut-outs, chamfers and recesses.
- **Relief:** how far a worn surface departs from its ideal shape, and on what share of it. Where a task asks for several dents, each must be a separate one.
- **Silhouette:** overlap (intersection over union) with the reference in every view.
- **Closed objects:** every object is a closed solid, also the extra pieces named `detail_…`. It has no open edge, no triangle that lies on another one, and a volume in each of its parts. There is no least thickness: a part counts as flat only if the rounding of its coordinates could account for its volume. Points that are at most 1 µm apart count as the same point, because rounding can split a seam. The `detail_` pieces are left out of the intersection check, since they may be set into a part.
- **Ground:** the scene's own `ground` must stay below z = 0.005, so nothing can hide in it.
- **Names and counts:** every part exists as often as stated. Unknown names fail.
- **Pictures:** every picture exists in the right size, and those of the engine do not show one flat colour. The mask that the engine rendered must match the mesh that it handed over, with an overlap of at least 0.98, so an engine cannot show one shape and hand over another.
- **The final run:** `submit` runs the scene once more for the final pictures, and a scene can build another shape then. So every condition is judged again on the meshes and pictures of that run, in the copy that is kept.

The silhouette and Clay pictures that the owner rates are drawn by the harness from the meshes of both arms, in the same way.

## The same conditions for both arms

- The model is `claude-opus-5-6` with effort `high`. The task text, limits, tools, messages and review are the same. Only the section *Engine* of the prompt differs, and a test checks this.
- The agent has the tools Read, Write and Edit in an empty folder, and `check`, `preview` and `submit`. It cannot run commands. It gets the results of the scripted checks in both arms, so the Blender arm does not have to write its own.
- Personal instructions, memories, skills, plugins, other tools and this repository are not loaded. Each run has its own folder and cannot read another one. A random first line keeps the prompt cache of one run from helping the next.
- The engine runs in a sandbox that refuses everything it does not name. It reads the system, its own installation and its own request, and it writes only into a folder of its own. There is no network, no home folder, no shared temporary folder, no other run and no other program. The harness does not follow links when it reads the result.
- An engine that stays open first renders the preview scene of `speed`, outside the clock, each time it starts. This compiles its shaders, which the sandbox keeps from being stored between the runs. The time is recorded as the warm-up. A benchmark needs this scene for both arms, so the start of one engine cannot count as work while the other is spared. The record lists every start and whether its warm-up succeeded, and a run with a start that lacks one is neither accepted nor judged. Only practice tasks run without the scene, and the record says so.
- Blender gets its full Python API, modifiers and nodes. The adapter hands over the shape as the final render sees it: with the render settings of the modifiers, and with curves and text as meshes. Objects that are hidden from the camera are refused, and so is what is drawn without being a surface, such as hair, point clouds, volume objects and grease pencil. Handlers do not run, motion blur and Freestyle are off, and displacement in a material is drawn as bump, so the pictures and the checked meshes show the same shape. Its process stays open between requests, which is its faster way. Previews use EEVEE and final pictures use Cycles on the CPU with denoising.
- The runs of both arms alternate, and the arm that starts changes from repeat to repeat. A benchmark keeps this order: no run starts for the first time before those that the plan puts first. If an arm cannot run, `run` says why and stops there. Practice goes on with the other arm.

## What is recorded

Each attempt writes `record.json` with `schema_version`. A value is either `{"status": "measured", "value": …, "unit": …}` or `{"status": "not_measured", "reason": …}`. A value that could not be measured is never 0 and never an estimate.

- **Time:** the clock starts when the task is sent to the agent and stops when a submission is accepted. It runs while the agent or the engine works. It stands still while the harness computes checks and sheets, and during the final render, which are recorded separately. The owner rates after all runs, so waiting for the owner is never part of it.
- **Tokens:** input, cache creation, cache read and output, as the agent program reports them. *Fresh* is input + cache creation + output. *Processed* is fresh + cache read. If a run is cut off, the count is incomplete and the value is not measured. The reason gives the lower bound.
- **Revisions:** every changed scene that is run by `check`, `preview` or `submit`. Running the same text again is not a new one.
- **Previews:** median and 95th percentile, separately for the first one of a process, with its start, and for later ones. In a run the warm-up comes first, so its previews are later ones. The 95th percentile needs at least 20 runs.
- **Memory:** the peak of the engine process, from the operating system. In a run it also covers the warm-up and the final render.
- **Programs:** the hashes of the engine, for Blender of its whole application, and of the agent program. The first run fixes them for the campaign, and another program is refused when work resumes. Links are followed to the real file first. The executable of the engine is hashed again at every start, which is recorded with the start, and both programs after the run. A run with another program is a `harness_error`.
- **Login:** the way the agent program logs in: `api_key`, `oauth_token` or `signed_in_account`. The first run fixes it too, and every record is compared with it. No key, token or account name is recorded, so a change from one signed-in account to another is not noticed.
- **Origin:** the hash of the plan, and the hash of the ledger line that started the attempt. That line holds a random `attempt_id` of 128 bits, so two copies of a campaign that start the same attempt in the same second still differ.
- Also: the final pictures and meshes with hashes, every condition with its measured value, every revision, the prompt, the transcript, the versions of model, agent program and engine, and the machine with its load.

User name, host name, home path, mail addresses and the values of `ANTHROPIC_API_KEY` and `CLAUDE_CODE_OAUTH_TOKEN` are removed from the text of the records, the logs and the details. Fields that hold an identifier, such as the model, the arm, the run or a hash, stay as they are if they look like one, because a user can be called like a part of a model name. The error output of the agent program is cleaned before it is written, and what a cut-off run left behind is cleaned again when work resumes.

## Failures, repeats and resuming

- `plan` fixes the order of all runs and copies the rules, tasks, prompts and hidden commitments, and the code of the checks and of the judgement. Later changes of the repository do not change a campaign, and changed code is refused before every attempt. The list of public tasks is copied too. From then on only the copies are used. Every file is read once, its hash is compared, and its content is taken from the same bytes.
- Publish the ledger head, for example in the Issue: after `plan`, before the first run, after each session of `run`, and after `packet`. `status` prints it again. A published head proves everything before it. The last line of the ledger must be a published one when the campaign is judged, so nothing can be added later. What happened between two published heads rests on the word of whoever ran it.
- A run that fails, times out or crashes ends alone. The next one starts with new processes and a new folder.
- `ledger.jsonl` only grows. Each line holds the hash of the line before, and each finished attempt the hash of its record, which holds the hashes of all its files. An attempt has exactly one start and one end, and a second end is refused. A missing, changed or additional attempt is found and refused. With the published heads this also covers a ledger that was rewritten as a whole.
- The ledger alone gives the state of a run, and one function (`moved`) decides which line may follow. Every other line is refused, when it is written and when the ledger is read:

  | State | Lines of the run so far | What may follow |
  |---|---|---|
  | `open` | none | `started` → `running` |
  | `running` | the last attempt has no end. It is at work, or it was cut off | `finished` → `done` with one of the seven results, `retry` with a status that is repeated, `exhausted` with such a status after the last repeat |
  | `retry` | the last attempt failed from outside, and a repeat is left | `started` → `running` |
  | `done` | the last attempt has a result | nothing |
  | `exhausted` | the last attempt failed from outside, and no repeat is left | nothing |

- An attempt that was cut off stays `running`, also if it was the last one that the rules allow. The next `run` recovers it first, and no packet or judgement is possible before. If its record is complete, that record counts. Otherwise the attempt ends as `interrupted`. A run that is done is never repeated.
- Every record names its plan and the ledger line that started it. Both are compared before an attempt gets its end, in a recovery too, and each time the campaign is read. So the folder of another campaign cannot take the place of an attempt. `run` then refuses to go on until the right folder is back.
- A last ledger line that a crash cut in half is replaced by a line that records the repair.
- Only faults from outside the work are repeated, at most twice: `api_error`, `harness_error`, `interrupted` and `wrong_model`. The reason is recorded. `wrong_model` means that the agent program named any other model than the one of the rules, even for a side task. Everything else is a result and is not repeated: the limits of time, tokens and revisions, giving up, an agent program that ends with an error of its own (`agent_error`), and a run whose accepted submission turns out to be over a limit (`overran`). With the accepted submission these are the seven results: `submitted`, `gave_up`, `time_limit`, `token_limit`, `revision_limit`, `overran` and `agent_error`. Any other status is refused, when it is written and when the ledger is read.
- Before each attempt, `run` checks that the agent program exists and is signed in. If not, it stops without starting the attempt.

## Judging rules

`benchmarks/modeling/rules.json` holds the numbers.

1. Every task is done three times by each arm.
2. A run **reaches the target** if its submission was accepted within all limits and the owner answers yes to "Would you accept this as finished work?" for its final picture. Every other run counts as infinitely slow and costly.
3. symplect3d **beats** the baseline in a metric of a task if both hold:
   - its median is clearly better: time and tokens at most 0.90 times those of the baseline, revisions at least one fewer, and
   - it is better in at least 7 of the 9 pairs of runs. Ties do not count. This is the guard against luck. With three repeats it is a fixed threshold, not a test of significance.
4. Tokens must be beaten both as fresh and as processed tokens, so neither way of counting can be chosen afterwards.
5. symplect3d **wins a task** if it beats the baseline in time, tokens and revisions, and the median rating of its final pictures is not lower.
6. It **wins the benchmark** if it wins more than half of all tasks, among them at least one hidden task, and its mean rating is not lower at any of the four stages. The mean of a stage is over every single rating of an arm, of all runs of all tasks. It is not a mean of medians. A run without an accepted submission counts as 0.
7. The judgement is made twice, once as recorded and once with every repeated run counted against symplect3d: its own as failed, those of the baseline as the best possible (no time, no tokens, no revisions, full rating). So nobody gains from dropping a run of either arm. One repeated run of the baseline is enough to raise its mean rating. It is a win only if both are. A baseline run that never got a result, because every attempt failed from outside, counts as the best possible in both.
8. Otherwise the verdict is `no_win`, and the report shows which metric of which task was lost. Practice tasks, runs that are open or not recovered, a plan that lacks a task, a run, a guide or a speed scene, a missing commitment or ledger heads that were not published give `not_judged`. Files that differ from their hash are refused, and there is no verdict. Runs that ended without a submission are results: if one arm, or nobody, submitted anything, the judgement is made by the same rules.

Time of rendering alone is never a win.

## Blind rating

The order matters, because each step fixes what the next one relies on:

1. Make the packet. Publish its hash and the ledger head.
2. The rater checks the packet and rates it.
3. The rater runs `check` with `--ratings` and **publishes the hash of the finished ratings**.
4. Only then is the key opened, and `judge` runs with that published hash.

```bash
python3 scripts/model_judge.py packet out/modeling/CAMPAIGN out/modeling/packet
python3 scripts/model_judge.py check out/modeling/packet --packet PACKET_HASH
python3 scripts/model_judge.py check out/modeling/packet --packet PACKET_HASH --ratings ratings.json
python3 scripts/model_judge.py judge out/modeling/CAMPAIGN --packet out/modeling/packet \
  --ratings ratings.json --ratings-sha256 RATINGS_HASH --key out/modeling/packet-key.json \
  --json out/modeling/report.json --published HEAD_OF_THE_PLAN HEAD_AFTER_THE_PACKET
```

The packet is a page with pictures. It always holds every accepted submission of the campaign, and it can only be made when all runs are done. If no run has a submission, the packet is empty and so are its ratings, and the steps stay the same. Making one is recorded in the ledger, and the report says how many were made. The folder also holds `packet.json` with the hashes of the page and of every picture. `packet` prints the hash of that file and writes it into the ledger. Publish it, and give it to the rater. The rater runs `check` before rating, and again with `--ratings` afterwards, which writes the hash into the ratings and prints the hash of the finished file. `judge` takes the published hash with `--ratings-sha256` and refuses any other ratings, because one changed answer can turn the verdict. It also refuses ratings that do not name the packet, and a folder in which a picture or the page was exchanged. Codes are random and differ between the stages, the order is random, and the pictures carry no metadata. The stages come in order: silhouette, Clay, lighting, final. Each entry gets 1 to 5 points. Give the rater only the folder. The key stays apart, and its hash is on the page, so it cannot be exchanged later. The person who makes the packet should not be the one who rates. Lighting and final pictures come from two renderers, and a person who knows them may recognize the style. Ask the rater to write down such guesses in the comments.

## Hidden tasks

Somebody who does not work on symplect3d writes a hidden task in the same format, with a random `nonce` of at least 32 characters, and keeps the file. Only its commitment is published:

```bash
python3 scripts/model_judge.py seal hidden-task.json    # prints the label and the SHA-256
python3 scripts/model_judge.py verify hidden-task.json  # later: does it match the commitment?
```

Add the output to `sealed` in `benchmarks/modeling/hidden.json` before the work on #189 to #191 is finished, and update its hash in `compliance/sources.json`. A campaign must hold every task in this list, so a committed one cannot be left out. The list now holds one task, `sealed-01`, whose text is kept outside the repository.

## Contract of the symplect3d arm

This is what #189 to #191 have to offer. It is the same contract that the Blender adapter meets. The names of the commands belong to this contract. The language of the scene text does not: `scene.s3d` is a provisional name for one text file.

| Command | Answer |
|---|---|
| `symplect3d scene contract` | prints `{"evidence_contract": 1}`, exit 0 |
| `symplect3d scene evidence SCENE --request FILE --out DIR` | writes the evidence into the new folder `DIR` |
| `symplect3d scene serve` | stays open and reads one JSON object per line from standard input: `{"scene": …, "request": …, "out": …}`. It answers each with one line `{"evidence": OUT, "exit": N}` on standard output and ends at the end of the input |

Exit codes: 0 written, 1 the scene has an error, 2 invalid request. For exit 1, `DIR/log.txt` says what is wrong and where, with line and column. An error in one request must not end `serve`.

The request:

```json
{"schema_version": 1, "quality": "preview", "size": [640, 480], "samples": 16, "meshes": true,
 "views": {"hero": {"projection": "perspective", "position": [1, -2, 1], "target": [0, 0, 0],
                    "up": [0, 0, 1], "fov_y_deg": 30},
           "front": {"projection": "orthographic", "position": [0, -3, 0], "target": [0, 0, 0],
                     "up": [0, 0, 1], "height_m": 0.4}},
 "images": [{"view": "front", "stage": "mask"}, {"view": "hero", "stage": "final"}]}
```

The answer in `DIR`:

```json
{"schema_version": 1, "units": "m", "up": "z",
 "engine": {"name": "symplect3d", "version": "0.7.0"},
 "objects": [{"name": "body", "mesh": "meshes/0000.ply"}],
 "images": [{"view": "front", "stage": "mask", "path": "images/front_mask.png"}]}
```

- **Objects:** names match `[a-z][a-z0-9_]{0,63}` and are unique. With `"meshes": false` the list is empty. `ground` is the ground plane and is not checked.
- **Meshes:** binary little-endian PLY with `float` `x y z`, optional normals `nx ny nz`, and `property list uchar uint vertex_indices` (or `int`) with triangles only. World coordinates in metres, Z up, faces outwards. Every object is closed, with no gap wider than 1 µm. No triangle lies on another one of the same object, and every part has a volume, however thin it is, as long as the rounding of the coordinates does not hide it. The surface may depart from the true one by at most a quarter of the tolerance of the checked size. The smallest tolerance of the public tasks is 1 mm, which makes 0.25 mm.
- **Images:** PNG, 8 bits per channel, exactly `size`.
  - `mask`: the objects black on white, without the ground and without soft edges
  - `draft`: a quick neutral view of the shape
  - `lighting`: the lights of the scene on a grey material
  - `final`: the materials and lights of the scene
- **Ground:** if the scene has no `ground`, a plane at z = 0 is added to every stage except `mask`. A `ground` of the scene itself stays below z = 0.005.
- **The same shape:** the pictures show exactly the meshes that are handed over. What a mesh cannot hold, such as displacement or an object hidden from the camera, must be refused or drawn without changing the silhouette.
- **Paths** in the manifest are relative and stay within `DIR`.
- The program needs no network, no home folder and no other program, and it writes only below `DIR` and the folder that `TMPDIR` names. Everything else is refused.
- Exit code 0 means that every picture of the request is there. Otherwise the run counts as failed.

When the contract is met, add `benchmarks/modeling/arms/symplect3d.md`, the guide for the agent, and `benchmarks/modeling/arms/symplect3d_speed_scene.s3d`, which builds the same 41 objects as the Blender one. Both arms then run without a change of the harness. Until both files exist, no campaign of `benchmark` tasks can be planned.

### What the tasks need at least

- From the scene text (#189): Z up (the unit of the file may be millimetres, and the evidence is converted to metres), stable names, positions and rotations, materials, lights and a world, errors with line and column
- From the shapes (#190): boxes with flat or round edges, cylinders, union, difference and intersection, copies at listed places and along an arc, and wear: uneven surfaces, chips, cracks, dents, rust that follows the shape
- From the loop (#191): the three commands above, a closed mesh for each object, orthographic and perspective cameras, the four stages

## Speed and size

`speed` measures the engines without an agent, on a scene of 41 objects in which one object moves between the runs:

```bash
python3 scripts/model_bench.py speed blender --runs 20 --json out/modeling/speed-blender.json
python3 scripts/model_bench.py speed symplect3d --symplect3d target/release/symplect3d \
  --label v0.6.1 --runs 20 --json out/modeling/speed-v0.6.1.json
```

It starts a new process for each picture (`process`) and also keeps one open (`resident`). It records the first and the later times with median and 95th percentile, the peak memory, the size of the program, the picture size and samples of each row, and the machine with its load. The pictures are checked after the clock has stopped, and a run without them counts as failed, whatever its exit code. Here the engine may use the shader cache of the system, as in daily use. Blender is measured in both ways. Compare like with like: the first with the first, the later with the later.

For a symplect3d without scene text the preview rows are not measured. One more row times the built-in scene `sunset_pole_clouds` as a baseline for later versions of symplect3d. It shows other content than the preview scene, so it must not be compared with Blender. The targets for speed and size are in [#188](https://github.com/tuzuminami/symplect3d/issues/188). Close other programs before you take numbers that you want to keep.

## Limits of the method

What the records protect against, and what they do not:

- **Covered:** mixed-up or interrupted runs, records, packets and ratings that differ from a published hash, an agent that reads files outside its task, and different conditions for the two arms.
- **Not covered:** somebody who changes the scripts themselves with the rights of the person who runs them, and somebody who invents all records before anything is published. A hash proves that a file did not change after its publication, not that its content is true.
- `judge` compares the hash of the ratings, but it cannot know when that hash was published, or when the key was opened. Only the time of the publication shows this, so publish it where others see the time.

- A model does not write the same text twice, so a repeated run does not give the same scene. `replay` evaluates the saved text again and compares the meshes and pictures instead. It first compares the text with its record, and runs nothing if they differ.
- Three repeats show large differences only.
- The model knows Blender's Python API from its training and has never seen the scene text of symplect3d. This is part of the question, and it favours Blender.
- Without an API key or token, the agent program uses the account that is signed in. Its mail address is then part of the context of the agent, in both arms alike, although no instructions or memories are loaded. Set `ANTHROPIC_API_KEY` or `CLAUDE_CODE_OAUTH_TOKEN` to use an empty settings folder. That way has not been tried with a real key.
- The program of the agent adds some text of its own, for example the date and the folder. It is the same for both arms.
- The silhouette check compares shapes, not looks. Wear, material and light are judged by the owner.
