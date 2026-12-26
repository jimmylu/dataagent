# `#[ignore]` 登记、校验与独立采集

本文说明三件事：`specs/ignored-tests.toml` 清单的口径、`scripts/check_ignored_tests.py` 的校验规则、
`.github/workflows/ignored-tests.yml` 的采集形态，以及把校验接进门禁的建议。

## 清单

`specs/ignored-tests.toml` 是受版本控制的机器可读清单，每条 `[[ignored_test]]` 记录一个被忽略的测试：

| 字段 | 含义 |
|---|---|
| `file` | 测试所在源文件（仓库相对路径） |
| `module` | 测试在测试二进制里的模块路径；根模块写空串 |
| `test` | 测试函数名 |
| `reason` | 原因分类，取自清单内的 `[[reason]]` 受控枚举 |
| `slice` | 所属切片，对应 `specs/<slice>/spec.toml` |
| `last_verified` | 有据可查的最后验证日期 `YYYY-MM-DD`，或 `未验证` |
| `evidence` | 证据文件路径，或 `未验证` |
| `result` | 该次验证的结论，只能是 `通过`、`失败`、`环境阻塞`；可省略，规则见下 |

`[[reason]]` 的 `attribute` 必须与源码里 `#[ignore = "..."]` 的文本逐字一致，`group` 是采集分组
（`postgresql`、`doris`、`postgresql-doris`、`external-images`）。

**证据口径**：`last_verified` 与 `evidence` 只在 evidence.md 里有明确日期、且记录点名该测试的
`--ignored`/`--include-ignored` 运行并给出结果时才填写。只按过滤器批量运行、文档没有日期、
或记录只是失败复现的，一律写 `未验证`，不得推断或补写。两项必须同时为 `未验证` 或同时给出。

**result 口径**：`last_verified` 不是 `未验证` 时必须给出 `result`；`result` 为 `环境阻塞` 时**禁止**填
`last_verified`（环境阻塞既不算通过也不算失败，不能靠日期把它算成已验证）。`result` 只能取
`通过`、`失败`、`环境阻塞` 三个值，其他值一律校验失败。

**回填口径**：回填只写一行结论（日期 + 命令 + 结果），不贴整份日志；日志留在采集 artifact 里，
需要细节时按 artifact 与运行 ID 查。采集状态为「采集不完整」或「清单校验失败」的运行**不得用于回填**。

## 校验

```sh
python3.11 scripts/check_ignored_tests.py
```

只用标准库，需要 Python 3.11+（`tomllib`）。脚本不执行任何测试，只做集合与字段校验：

- 源码里实际的 `#[ignore]` 属性集合与清单条目一一对应，清单多、清单少都失败。
- 每条清单的 `reason` 必须在受控枚举内，且源码属性文本必须与该分类的 `attribute` 逐字一致。
- 源码新增 `#[ignore]` 而没有登记、或属性没有写原因文本，都会报错并带出文件与行号。
- `module` 必须与 `mod`/`#[path]` 声明推导出的模块路径一致，防止 `--exact` 过滤器写错。
- `slice` 必须存在 `specs/<slice>/spec.toml`；该测试若被某个切片的验收映射覆盖，`slice` 必须在映射内。
- `last_verified` 必须是 `YYYY-MM-DD`（且是有效日期）或 `未验证`；`evidence` 必须存在或为 `未验证`；两者必须同时给出或同时为 `未验证`。
- `result` 省略或取 `通过`、`失败`、`环境阻塞`；`last_verified` 非 `未验证` 时缺 `result` 报错；`result` 为 `环境阻塞` 却填了 `last_verified` 报错。
- 字段集合必须恰为 `file`、`module`、`test`、`reason`、`slice`、`last_verified`、`evidence`，可另带 `result`，多字段或少字段都报错。

解析口径：先按行首（忽略缩进）`#[ignore` 收进所有候选属性行，因此整行注释与字符串里的字面量不会被计入；
候选行必须能整行解析成 `#[ignore]` 或 `#[ignore = "..."]`。**行尾带注释（`#[ignore = "..."] // 说明`）与
多行属性（`#[ignore =` 换行）都不能整行解析，一律报错，不允许静默跳过**——旧实现只认整行以 `]` 结尾的写法，
这两类会静默漏登记。属性后 16 行内找不到 `fn` 同样视为无法解析并报错。

反向场景自测：`python3.11 scripts/test_check_ignored_tests.py`（纯标准库），在临时仓库根上跑同一脚本，
至少覆盖「行尾注释未登记」「多行属性未登记」两种必须失败的写法，以及 `result` 的三条规则。

## 接线（本轮只接采集 workflow）

- 本轮已接：`.github/workflows/ignored-tests.yml` 在 checkout 之后跑 `python3 scripts/check_ignored_tests.py`
  与反向场景自测，失败在 `status.json` 里记为「清单校验失败」，不落进「环境阻塞」。
- 留到下一批：把脚本作为新阶段加进 `scripts/check.py` 的命令表（放在 `check_specs.py` 之后），
  以及 `ci.yml` 的 `semantic` 快作业在 `specs/**` 命中时挂载它（该挂载在接线分支另行提交）。

- 脚本位置：`scripts/check_ignored_tests.py`。`scripts/` 在 `ci.yml` 的 `changes` 作业里属于 rust 过滤口径（`^(crates|specs|scripts|validation|deploy)/`），改动会触发 `rust-gate`。
- 清单位置：`specs/ignored-tests.toml`。`specs/` 同时被 rust-gate 与 semantic 维度覆盖，两条路径都能触发。`scripts/check_specs.py` 只匹配 `specs/*/spec.toml`，不会误吞这个文件。
- 挂载点：建议作为新阶段加进 `scripts/check.py` 的命令表（放在 `check_specs.py` 之后），由 `rust-gate` 的 `python3 scripts/check.py` 一并执行；同时在 `scripts/test_harness.py` 里补该脚本的自测用例。这一步会改 `ci.yml` 之外的既有文件，留给下一批。
- 为什么不能只放在 `docs/` 或 `openspec/`：这两个目录不在 `ci.yml` 任何一个作业的路径过滤里（rust 覆盖 `crates|specs|scripts|validation|deploy` 与 `Cargo.toml`/`Cargo.lock`/`rust-toolchain.toml`/`about.toml`，python 覆盖 `src|tests|agents|config` 与 `pyproject.toml`/`uv.lock`，web 覆盖 `web/**`）。只改这两个目录时 `changes` 作业会把三个门禁全部置为 `false`，脚本根本不会被执行，属于零门禁区。
- 放在 `src/`、`tests/`、`agents/`、`config/` 也不合适：它们只触发 python 作业，而 `uv run ruff check .` 与 `uv run pytest` 不会调用这个脚本，纯 Rust 改动也不会触发 python 作业。

## 采集 workflow

`.github/workflows/ignored-tests.yml` 是独立 workflow，不是门禁：

- 触发只有 `workflow_dispatch` 与每周一定时（`23 18 * * 1` UTC），不监听 `pull_request`，不 `needs` `rust-gate`。
- 作业级 `continue-on-error: true`，任何 PR 都不会因为它变红。
- 分组由 `derive` 作业用 `tomllib` 读 `specs/ignored-tests.toml` 的 `[[reason]].group` 派生，`collect` 的 matrix 用
  `fromJSON(needs.derive.outputs.groups)`；**没有第二处硬编码 matrix，派生步骤失败即失败，不回退到硬编码分组**。
  测试名用 `module::test` 加 `--exact` 精确过滤：`cargo test --workspace --all-features --locked --lib --tests -- --include-ignored --test-threads=1 --exact …`
- 预检按分组准备环境：`postgresql` 装并校验 `initdb`/`pg_ctl`/`psql`/`pg_dump`/`pg_restore`，`doris` 与 `postgresql-doris` 额外要求 `docker` 可用并按 digest 拉取 Doris 镜像，`external-images` 要求 PostgreSQL 工具与 `docker`。
- 版本固定：Doris 镜像按 digest 固定为 `apache/doris@sha256:82a5cabc7900ebcd3d080412d636c0cebd6602799fffe2605c652b2ea7d42609`
  （`all-in-one-4.1.3` 的 OCI image index digest，2026-12-26 从两个独立镜像站取到同一值），实际 `RepoDigests` 与
  apt 包版本一起写进 `status.json`；apt 按 ubuntu-24.04 noble-updates 固定为
  `postgresql=16+257build1.1`、`postgresql-contrib=16+257build1.1`、`postgresql-16=16.16-0ubuntu0.24.04.1`、
  `postgresql-client-16=16.16-0ubuntu0.24.04.1`，仓库更新后必须显式改 `APT_PIN`，装不上就记为环境阻塞。
  Doris 镜像用 `actions/cache` 缓存成 tar（key 含 digest），命中时 `docker load`，未命中才按 digest 拉取。
- 只采集、不设阈值：每组把 `cargo-test.log`、`preflight.log`、`filters.txt`、`command.txt`、`status.json` 归档成 artifact，并在作业摘要里写明状态与耗时。
- 五种状态：通过、失败、环境阻塞、采集不完整、清单校验失败。
  - **只有预检失败算环境阻塞**；环境阻塞既不算通过也不算失败，不能计为兼容通过。
  - 预检通过而实际执行数少于清单预期、清单里没有该分组的测试、或采集步骤没启动，单列「采集不完整」，
    并写明「过滤器或清单不匹配，不是环境问题」；该状态**不得用于回填**。
  - 清单校验或反向场景自测失败记为「清单校验失败」，**不落进环境阻塞**，同样不得用于回填。
  - 编译失败与用例失败记为失败，同样只是记录，不阻塞任何 PR。
  - `status.json` 里 `backfill_allowed` / `backfill_result` / `backfill_note` 写明这次运行能不能回填、能回填成什么。
- artifact 的 `if-no-files-found` 是 `error`：缺结果必须显式失败，作业级 `continue-on-error` 不会因此把整条 workflow 变红。

## 已知限制

- 预检只能发现环境级阻塞。测试内部才暴露的环境问题（例如外部目录镜像拉取失败）会记为失败，需要人工判读。
- 分类只覆盖当前 51 处标注的十种原因；新增原因必须先在清单里加 `[[reason]]` 条目，否则校验失败。
- `derive` 作业失败（例如清单 TOML 本身解析不了）时 `collect` 全部被跳过，不会产出 `status.json`；这是显式失败，
  不落进「环境阻塞」，也不产生任何可回填结论。
- 镜像 digest 与 apt 版本是 2026-12-26 的取值：digest 需按 tag 复核，apt 版本会随 noble-updates 变化，
  过期后预检会失败并记为环境阻塞。
