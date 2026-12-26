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

`[[reason]]` 的 `attribute` 必须与源码里 `#[ignore = "..."]` 的文本逐字一致，`group` 是采集分组
（`postgresql`、`doris`、`postgresql-doris`、`external-images`）。

**证据口径**：`last_verified` 与 `evidence` 只在 evidence.md 里有明确日期、且记录点名该测试的
`--ignored`/`--include-ignored` 运行并给出结果时才填写。只按过滤器批量运行、文档没有日期、
或记录只是失败复现的，一律写 `未验证`，不得推断或补写。两项必须同时为 `未验证` 或同时给出。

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

解析口径：只认行首（忽略缩进）为 `#[ignore` 的属性行，因此注释与字符串里的字面量不会被计入；
属性后 16 行内找不到 `fn` 视为无法解析并报错。

## 接线建议（本轮未改 `ci.yml`）

- 脚本位置：`scripts/check_ignored_tests.py`。`scripts/` 在 `ci.yml` 的 `changes` 作业里属于 rust 过滤口径（`^(crates|specs|scripts|validation|deploy)/`），改动会触发 `rust-gate`。
- 清单位置：`specs/ignored-tests.toml`。`specs/` 同时被 rust-gate 与 semantic 维度覆盖，两条路径都能触发。`scripts/check_specs.py` 只匹配 `specs/*/spec.toml`，不会误吞这个文件。
- 挂载点：建议作为新阶段加进 `scripts/check.py` 的命令表（放在 `check_specs.py` 之后），由 `rust-gate` 的 `python3 scripts/check.py` 一并执行；同时在 `scripts/test_harness.py` 里补该脚本的自测用例。这一步会改 `ci.yml` 之外的既有文件，留给下一批。
- 为什么不能只放在 `docs/` 或 `openspec/`：这两个目录不在 `ci.yml` 任何一个作业的路径过滤里（rust 覆盖 `crates|specs|scripts|validation|deploy` 与 `Cargo.toml`/`Cargo.lock`/`rust-toolchain.toml`/`about.toml`，python 覆盖 `src|tests|agents|config` 与 `pyproject.toml`/`uv.lock`，web 覆盖 `web/**`）。只改这两个目录时 `changes` 作业会把三个门禁全部置为 `false`，脚本根本不会被执行，属于零门禁区。
- 放在 `src/`、`tests/`、`agents/`、`config/` 也不合适：它们只触发 python 作业，而 `uv run ruff check .` 与 `uv run pytest` 不会调用这个脚本，纯 Rust 改动也不会触发 python 作业。

## 采集 workflow

`.github/workflows/ignored-tests.yml` 是独立 workflow，不是门禁：

- 触发只有 `workflow_dispatch` 与夜间定时，不监听 `pull_request`，不 `needs` `rust-gate`。
- 作业级 `continue-on-error: true`，任何 PR 都不会因为它变红。
- 四个分组由清单的 `[[reason]].group` 派生，测试名用 `module::test` 加 `--exact` 精确过滤：`cargo test --workspace --all-features --locked --lib --tests -- --include-ignored --test-threads=1 --exact …`
- 预检按分组准备环境：`postgresql` 装并校验 `initdb`/`pg_ctl`/`psql`/`pg_dump`/`pg_restore`，`doris` 与 `postgresql-doris` 额外要求 `docker` 可用并预拉 `apache/doris:all-in-one-4.1.3`，`external-images` 要求 PostgreSQL 工具与 `docker`。
- 只采集、不设阈值：每组把 `cargo-test.log`、`preflight.log`、`filters.txt`、`command.txt`、`status.json` 归档成 artifact，并在作业摘要里写明状态与耗时。
- 三种状态：通过、失败、环境阻塞。预检不通过、清单里没有该分组的测试、采集步骤没启动、或实际执行数少于清单预期时标为环境阻塞；环境阻塞既不算通过也不算失败，不能计为兼容通过。编译失败与用例失败记为失败，同样只是记录，不阻塞任何 PR。

## 已知限制

- 预检只能发现环境级阻塞。测试内部才暴露的环境问题（例如外部目录镜像拉取失败）会记为失败，需要人工判读。
- 分类只覆盖当前 51 处标注的十种原因；新增原因必须先在清单里加 `[[reason]]` 条目，否则校验失败。
