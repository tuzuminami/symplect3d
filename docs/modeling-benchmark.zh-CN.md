# 建模基准测试

[English](modeling-benchmark.md) | [日本語](modeling-benchmark.ja.md)

本基准测试只回答一个问题：同一个 AI 智能体为 symplect3d 编写场景文本时，与用 Python 驱动 Blender 相比，能否在画面质量不降低的前提下，用更短的时间、更少的 token 和更少的修改次数得到目标形状？以下规则在首次运行之前写定，并且允许 symplect3d 落败。

**现状：** 任务、检查、测量工具和规则均已具备。Blender 一方可以运行。symplect3d 目前还没有场景文本（[#189](https://github.com/tuzuminami/symplect3d/issues/189)、[#190](https://github.com/tuzuminami/symplect3d/issues/190)、[#191](https://github.com/tuzuminami/symplect3d/issues/191)），因此 symplect3d 一方**未测量**。正式任务从未运行过，所以没有任何结果。

| 作用 | 位置 |
|---|---|
| 运行、记录、速度测量 | `scripts/model_bench.py` |
| 盲评材料、判定、隐藏任务 | `scripts/model_judge.py` |
| 检查与参考视图 | `scripts/model_geometry.py` |
| 启动并测量两个引擎 | `scripts/model_engine.py` |
| 任务、规则、提示词、对照方的适配器 | `benchmarks/modeling/` |

## 运行方法

需要 macOS（用 `sandbox-exec` 隔离引擎）、Python 3.10 或更高版本、与 Checks 工作流相同版本的 OpenCV 和 NumPy、Claude Code 以及 Blender。测试既不需要智能体，也不需要 Blender，在 Linux 上同样可以运行。

```bash
# 练习：一个非常简单的任务，永远不参与判定。
python3 scripts/model_bench.py plan out/modeling/practice \
  --tasks benchmarks/modeling/tasks/practice_step_block.json --repeats 1
python3 scripts/model_bench.py run out/modeling/practice
python3 scripts/model_bench.py status out/modeling/practice

# 重新评估已提交的场景，并比较网格和图像。
python3 scripts/model_bench.py replay out/modeling/practice practice_step_block-blender-1
```

`run` 会调用付费模型。中途停止后，`run` 会从停下的地方继续。symplect3d 一方可用之后，用 `--symplect3d` 指定编译好的程序。对于正式（`benchmark`）任务，如果缺少或改动了公开任务、隐藏任务没有公开哈希，或者重复次数与规则不符，则拒绝制定计划。

运行记录放在 Git 忽略的 `out/` 中。结果须经项目所有者审阅后才能公开。

## 任务

| 任务 | 考察内容 |
|---|---|
| `sf_housing` | 精确尺寸、倒角、沉入的螺栓、开口 |
| `stone_stair_doorway` | 重复的石块、沿曲线的拱、磨损的边缘 |
| `weathered_rock` | 在限定范围内的自然形态、裂缝、崩缺的表面 |
| `riveted_plate` | 凹痕、接缝、铆钉、锈迹 |
| `practice_step_block` | 无，仅用来证明测量工具能够工作 |

每个任务文件包含规格、上限、固定相机、由脚本检查的条件，以及由所有者判断的要点。参考视图根据文件中的数值绘制。不使用外部图片、模型或纹理，也没有涉及人物的任务。

两方和所有任务的上限相同：工作时间 3600 秒、新增 token 400,000、修改 30 次。

## 检查

两个引擎交出格式相同的“证据”，检查只看这些证据：每个具名物体一个封闭的三角形网格，以及固定相机的图像。

- **尺寸：** 大小、间隙、位置以及圆弧上的等距排列，按任务的公差检查。
- **接地与接触：** 物体的最低点，以及它所在支撑面的高度。
- **相交：** 两个物体互相嵌入的深度。不是封闭实体的物体判为不合格。
- **填充：** 指定的长方体内有多少被填满，用于开口、倒角和凹槽。
- **起伏：** 风化表面偏离理想形状的距离，以及所占的比例。如果任务要求多处凹痕，还会检查它们彼此分开。
- **轮廓：** 每个视图中与参考的重叠程度（交并比）。
- **封闭实体：** 每个物体都是封闭实体，名称以 `detail_…` 开头的附加部件也不例外。物体不得有开放边，不得有与其他三角形重叠的三角形，并且每个部分都必须有体积。舍入误差可能使接缝裂开，因此实际距离不超过 1 µm 的点视为同一点。`detail_` 部件可以嵌入其他部件，所以不参与相交检查。
- **地面：** 场景自带的 `ground` 必须低于 z = 0.005，以免在地面中隐藏物体。
- **名称与数量：** 每个部件的数量符合规定。未知名称判为不合格。
- **图像：** 所有图像都存在且大小正确，并且引擎的图像不是单一颜色。引擎渲染的遮罩与其交出的网格的重叠程度至少为 0.98，因此引擎无法展示一种形状而交出另一种。
- **最终运行：** `submit` 会为最终图像再次运行场景，而场景这时可能构建出另一种形状。因此会用该次运行的网格和图像重新判定全部条件，判定对象就是所保存的副本。

所有者评分用的轮廓图和 Clay 图，由测量工具根据两方的网格以相同方式绘制。

## 两方相同的条件

- 模型为 `claude-opus-5-6`，effort 为 `high`。任务文本、上限、工具、消息和评审均相同。提示词中只有 *Engine* 一节不同，并由测试验证。
- 智能体在空文件夹中使用 Read、Write、Edit，以及 `check`、`preview`、`submit`，不能执行命令。两方都会得到脚本检查的结果，因此 Blender 一方无须自己编写检查。
- 不加载个人指令、记忆、技能、插件、其他工具以及本仓库。每次运行使用独立的文件夹，无法读取其他运行。首行为随机内容，使一次运行的提示词缓存不会帮助下一次运行。
- 引擎在沙箱中运行，凡未明确列出的操作一律拒绝。它只能读取系统、自身的安装内容和自己的请求，只能写入自己的文件夹。它无法访问网络、主目录、共享临时文件夹、其他运行或其他程序。测量工具读取结果时不跟随链接。
- 保持打开的引擎每次启动后，先在计时之外渲染 `speed` 的预览场景，以完成着色器编译，因为沙箱不允许在各次运行之间保存编译结果。所用时间记为预热（warm-up）。没有该场景的一方不做预热，并在记录中注明。
- Blender 可以使用完整的 Python API、修改器和节点。适配器交出的是最终渲染所见的形状：修改器采用渲染设置，曲线和文字转换为网格。对相机隐藏的物体会被拒绝，毛发、点云、体积物体和蜡笔等不以表面形式绘制的内容也会被拒绝。处理函数（handler）不会运行，运动模糊和 Freestyle 均关闭，材质中的置换按凹凸绘制。因此图像与受检网格的形状相同。它的进程在各次请求之间保持打开，这是对它更有利、更快的用法。预览使用 EEVEE，最终图像使用 CPU 上的 Cycles 并开启降噪。
- 两方交替运行，并且每次重复时交换先后顺序。

## 记录内容

每次尝试都会写出带有 `schema_version` 的 `record.json`。每个值要么是 `{"status": "measured", "value": …, "unit": …}`，要么是 `{"status": "not_measured", "reason": …}`。无法测量的值绝不写成 0 或估计值。

- **时间：** 从把任务发给智能体时开始，到提交被接受时停止。只有智能体或引擎在工作时才计时。测量工具计算检查和总览图时以及最终渲染期间停止计时，这些时间另行记录。所有者在全部运行结束后才评分，因此不包含等待所有者的时间。
- **Token：** 输入、缓存写入、缓存读取和输出，取自智能体程序的报告。“新增（fresh）”为输入 + 缓存写入 + 输出，“处理（processed）”为新增 + 缓存读取。运行被中途切断时计数不完整，记为未测量，并在原因中给出下限。
- **修改次数：** 内容有变化并由 `check`、`preview` 或 `submit` 运行过的场景数。再次运行相同文本不计入。
- **预览：** 中位数和第 95 百分位数，把包含启动的进程首次请求与之后的请求分开。在运行中，预热是首次请求，因此预览都计入之后的请求。第 95 百分位数至少需要 20 次测量。
- **内存：** 由操作系统给出的引擎进程峰值。在运行中还包括预热和最终渲染。
- **程序：** 引擎（Blender 为整个应用程序）和智能体程序的哈希。首次运行时固定，继续运行时如换用其他程序则拒绝。
- 此外还保存：最终图像和网格及其哈希、每个条件的测量值、每个修改版本、提示词、对话记录、模型与智能体程序及引擎的版本，以及机器及其负载。

用户名、主机名、主目录路径、邮件地址，以及环境变量 `ANTHROPIC_API_KEY` 和 `CLAUDE_CODE_OAUTH_TOKEN` 的值，会从记录中去除。智能体程序的错误输出在写入之前就会清理；被中途切断的运行留下的文件，在继续时会再次清理。

## 失败、重试与继续

- `plan` 确定所有运行的顺序，并复制规则、任务、提示词、隐藏任务的哈希，以及检查和判定的代码。之后对仓库的改动不会影响已制定的计划；代码如有改动，则拒绝处理。
- 请公开账本哈希（ledger head），例如写在 Issue 中：在 `plan` 之后、首次运行之前，每次 `run` 结束之后，以及 `packet` 之后。`status` 会再次显示它。已公开的哈希可以证明它之前的全部记录。判定时，账本最后一行的哈希必须已经公开，因此事后无法再追加内容。两次公开之间发生的事情，只能依靠执行者的说明。
- 失败、超时或崩溃只影响该次运行。下一次运行使用新的进程和新的文件夹。
- `ledger.jsonl` 只追加。每一行包含上一行的哈希，每个完成的尝试包含其记录的哈希，而记录包含该次尝试全部文件的哈希。每次尝试只有一个开始和一个结束，第二个结束会被拒绝。缺失、被改动或多出的尝试都会被发现并拒绝。对照已公开的哈希，还能发现整个账本被重写的情况。
- 已完成的运行绝不重做。中途被切断的运行在继续时记为 `interrupted`；如果其记录已经完整，则采用该记录。如果崩溃使账本最后一行残缺，则删除该行，并记录这次修复。
- 只有原因在工作之外的 `api_error`、`harness_error`、`interrupted` 和 `wrong_model` 才重试，最多两次，并记录原因。`wrong_model` 表示智能体程序使用过规则以外的任何模型，即使只用于辅助处理。其他情况都属于结果，不会重试：达到时间、token 或修改次数上限，中途放弃，智能体程序因自身错误而结束（`agent_error`），以及提交被接受后才发现超出上限（`overran`）。
- 每次尝试之前，`run` 都会确认智能体程序存在并且已登录。否则不开始该次尝试，直接停止。

## 判定规则

具体数值见 `benchmarks/modeling/rules.json`。

1. 每一方把每个任务各做三次。
2. 如果提交在所有上限之内被接受，并且所有者针对最终图像对“您是否愿意把它作为成品接受？”回答“是”，则该次运行**达到目标**。其他运行的时间和成本一律按无穷大计算。
3. 在某个任务的某项指标上，symplect3d 须同时满足以下两点才算**胜过**对照方：
   - 中位数明显更好：时间和 token 不超过对照方的 0.90 倍，修改次数至少少一次；
   - 在 9 组两两比较中至少有 7 组更好，平局不计。这是为了防止靠运气取胜。只重复三次时，这只是固定阈值，而不是统计显著性检验。
4. token 必须在“新增”和“处理”两种口径上都胜出，以免事后挑选有利的算法。
5. 如果时间、token 和修改次数全部胜出，并且最终图像评分的中位数不低于对照方，则 symplect3d **赢得该任务**。
6. 如果赢得半数以上的任务，其中至少有一个隐藏任务，并且平均评分在四个阶段中均不低于对照方，则**赢得基准测试**。每个阶段的平均值取自该方所有任务、所有运行的每一个评分，而不是各任务中位数的平均。没有被接受的提交的运行按 0 分计算。
7. 判定进行两次：一次按原始记录，一次把所有重试过的运行都按不利于 symplect3d 的方式计算：symplect3d 的运行算作失败，对照方的运行算作可能的最佳结果（时间、token 和修改次数为 0，评分为满分）。因此，舍弃任何一方的运行都得不到好处。对照方只要有一次运行重试过，其平均评分就会提高。两次都获胜才算获胜。如果对照方的某次运行因外部原因导致所有尝试都失败而没有结果，则在两次判定中都算作最佳结果。
8. 其他情况为 `no_win`，报告会列出在哪个任务的哪项指标上落败。练习任务、未完成的运行、缺少隐藏任务的哈希或未公开账本哈希，结果为 `not_judged`。

仅凭渲染时间绝不算获胜。

## 盲评

```bash
python3 scripts/model_judge.py packet out/modeling/CAMPAIGN out/modeling/packet
python3 scripts/model_judge.py check out/modeling/packet --packet PACKET_HASH
python3 scripts/model_judge.py check out/modeling/packet --packet PACKET_HASH --ratings ratings.json
python3 scripts/model_judge.py judge out/modeling/CAMPAIGN --packet out/modeling/packet \
  --ratings ratings.json --key out/modeling/packet-key.json --json out/modeling/report.json \
  --published HEAD_OF_THE_PLAN HEAD_AFTER_THE_PACKET
```

`packet` 生成一个带图像的评分页面。页面始终包含所有被接受的提交，并且只有在全部运行结束后才能生成。每次生成都会写入账本，报告会列出生成的次数。文件夹中还有 `packet.json`，其中列出页面和每张图像的哈希。`packet` 会显示该文件的哈希，并写入账本。请公开这个哈希，并交给评分者。评分者在评分之前运行 `check`，评分之后再加上 `--ratings` 运行一次，后者会把哈希写入评分文件。`judge` 会拒绝没有该哈希的评分，以及图像或页面被替换过的文件夹。代码为随机值，并且各阶段不同；顺序随机；图像不含元数据。依次评审轮廓、Clay、照明和最终图像，每项给 1 至 5 分。只把文件夹交给评分者，对照表另行保管。对照表的哈希写在页面上，因此事后无法替换。建议制作材料的人与评分的人不是同一人。照明图和最终图来自两个不同的渲染器，熟悉它们的人可能会认出风格。如有这种猜测，请评分者写在评论中。

## 隐藏任务

由不参与 symplect3d 开发的人按相同格式编写隐藏任务，在 `nonce` 中写入至少 32 个字符的随机值，并自行保管文件。只公开其哈希：

```bash
python3 scripts/model_judge.py seal hidden-task.json    # 显示标签和 SHA-256
python3 scripts/model_judge.py verify hidden-task.json  # 日后检查是否与公开的哈希一致
```

请在 #189 至 #191 的工作完成之前，把显示的内容加入 `benchmarks/modeling/hidden.json` 的 `sealed`，并更新 `compliance/sources.json` 中的哈希。正式计划必须包含此列表中的所有任务，因此已公开哈希的任务不能事后去掉。目前列表中有一项任务 `sealed-01`，其正文保存在仓库之外。

## symplect3d 一方的契约

以下是 #189 至 #191 需要提供的内容，Blender 的适配器也满足同一契约。命令名称由本契约规定，场景文本的语法则不作规定。`scene.s3d` 只是一个文本文件的临时名称。

| 命令 | 响应 |
|---|---|
| `symplect3d scene contract` | 输出 `{"evidence_contract": 1}`，退出码 0 |
| `symplect3d scene evidence SCENE --request FILE --out DIR` | 把证据写入新文件夹 `DIR` |
| `symplect3d scene serve` | 保持打开，从标准输入每行读取一个 JSON 对象 `{"scene": …, "request": …, "out": …}`，对每个请求在标准输出上返回一行 `{"evidence": OUT, "exit": N}`，输入结束时退出 |

退出码：0 表示已写出，1 表示场景有错误，2 表示请求无效。退出码为 1 时，`DIR/log.txt` 用行号和列号说明错误内容和位置。单个请求的错误不得使 `serve` 退出。

请求：

```json
{"schema_version": 1, "quality": "preview", "size": [640, 480], "samples": 16, "meshes": true,
 "views": {"hero": {"projection": "perspective", "position": [1, -2, 1], "target": [0, 0, 0],
                    "up": [0, 0, 1], "fov_y_deg": 30},
           "front": {"projection": "orthographic", "position": [0, -3, 0], "target": [0, 0, 0],
                     "up": [0, 0, 1], "height_m": 0.4}},
 "images": [{"view": "front", "stage": "mask"}, {"view": "hero", "stage": "final"}]}
```

写入 `DIR` 的响应（`manifest.json`）：

```json
{"schema_version": 1, "units": "m", "up": "z",
 "engine": {"name": "symplect3d", "version": "0.7.0"},
 "objects": [{"name": "body", "mesh": "meshes/0000.ply"}],
 "images": [{"view": "front", "stage": "mask", "path": "images/front_mask.png"}]}
```

- **物体：** 名称须符合 `[a-z][a-z0-9_]{0,63}` 且不重复。`"meshes": false` 时列表为空。`ground` 是地面，不参与检查。
- **网格：** 小端二进制 PLY，包含 `float` 类型的 `x y z`、可选法线 `nx ny nz`，以及 `property list uchar uint vertex_indices`（也可用 `int`），只使用三角形。坐标为世界坐标，单位为米，Z 轴向上，面朝外。每个物体都必须封闭，不得有超过 1 µm 的缝隙。同一物体的三角形不得互相重叠，每个部分都必须有体积。与真实表面的偏差不得超过所检查尺寸公差的四分之一。公开任务的最小公差为 1 mm，即 0.25 mm。
- **图像：** 每通道 8 位的 PNG，大小与 `size` 完全一致。
  - `mask`：白底黑色物体，不含地面，边缘不做柔化
  - `draft`：用于快速查看形状的中性图像
  - `lighting`：灰色材质加上场景照明
  - `final`：场景的材质与照明
- **地面：** 如果场景没有 `ground`，则在 `mask` 以外的所有阶段加入 z = 0 的平面。场景自带的 `ground` 必须低于 z = 0.005。
- **形状一致：** 图像显示的形状必须与交出的网格完全一致。网格无法表达的内容，例如置换或对相机隐藏的物体，必须拒绝，或者在不改变轮廓的情况下绘制。
- 清单中的**路径**为相对路径，并且位于 `DIR` 之内。
- 程序不需要网络、主目录或其他程序，只写入 `DIR` 之下和 `TMPDIR` 所指的文件夹，其他操作一律拒绝。
- 退出码 0 表示所请求的图像全部存在。否则该次运行计为失败。

满足契约后，加入面向智能体的指南 `benchmarks/modeling/arms/symplect3d.md`，以及与 Blender 场景构建相同 41 个物体的 `benchmarks/modeling/arms/symplect3d_speed_scene.s3d`。这样无须修改测量工具，两方都能运行。

### 任务至少需要的功能

- 场景文本（#189）：Z 轴向上的坐标（文件可以使用毫米，输出证据时换算为米）、稳定的名称、位置和旋转、材质、灯光和环境、带行号和列号的错误信息
- 造型词汇（#190）：带平倒角或圆角的长方体、圆柱、并集、差集和交集、按指定位置和沿圆弧复制，以及风化效果：不平的表面、崩缺、裂缝、凹痕、随形状分布的锈迹
- 检查循环（#191）：上述三个命令、每个物体的封闭网格、正交和透视相机、四个阶段

## 速度与大小

`speed` 在不使用智能体的情况下测量引擎。场景有 41 个物体，每次运行移动其中一个：

```bash
python3 scripts/model_bench.py speed blender --runs 20 --json out/modeling/speed-blender.json
python3 scripts/model_bench.py speed symplect3d --symplect3d target/release/symplect3d \
  --label v0.6.1 --runs 20 --json out/modeling/speed-v0.6.1.json
```

测量分两种方式：每张图像启动新进程（`process`），以及保持一个进程打开（`resident`）。记录首次和之后各次的中位数与第 95 百分位数、内存峰值、程序大小、每一行的图像大小与采样数，以及机器及其负载。图像在停止计时之后检查，缺少图像的运行无论退出码如何都计为失败。仅在此项测量中，引擎可以像日常使用一样使用系统的着色器缓存。Blender 也用两种方式测量。请用首次与首次比较，用之后的与之后的比较。

没有场景文本的 symplect3d，其预览行为未测量。另有一行记录内置场景 `sunset_pole_clouds` 的时间，作为与 symplect3d 后续版本比较的基线。它的内容与预览场景不同，因此不得与 Blender 比较。速度与大小的目标见 [#188](https://github.com/tuzuminami/symplect3d/issues/188)。测量需要保留的数据时，请关闭其他程序。

## 本方法的局限

- 模型不会两次写出相同的文本，因此重复运行不会得到相同的场景。`replay` 改为重新评估已保存的文本，并比较网格和图像。
- 重复三次只能显示较大的差异。
- 模型在训练中已经了解 Blender 的 Python API，却从未见过 symplect3d 的场景文本。这也是问题的一部分，并且对 Blender 有利。
- 如果没有设置 API 密钥或令牌，智能体程序会使用已登录的账户。此时账户的邮件地址会进入智能体的上下文，两方相同，但不会加载任何指令或记忆。设置 `ANTHROPIC_API_KEY` 或 `CLAUDE_CODE_OAUTH_TOKEN` 后，将使用空的设置文件夹。该方式尚未用真实密钥试过。
- 智能体程序会自行加入少量文本，例如日期和文件夹。两方的内容相同。
- 轮廓检查只比较形状，不比较外观。风化、材质和光照由所有者判断。
