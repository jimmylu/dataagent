# 验证记录

2026-12-15，基线 `ec527ca`。抽取状态后首次构建报 `E0505`，锁中毒错误可能保留 `MutexGuard`。在登记阶段消去错误中的锁引用后，工作线程只捕获服务、任务与请求数据。

`cargo test --workspace --locked --all-features --lib --test doris_execution_parity --no-fail-fast -- approved_model_contracts rejects_duplicate_permits analysis_edge_cases cancellation_keeps_slot failure_blocks_registry` 通过 5 项。另见[共同门禁](../037f-compile-baseline/evidence.md)。

- H3751 未知 ID 取消失败，重复登记优先于容量不足。取消可重复，工作结束后才恢复名额。完成后取消找不到任务。
- H3752 工作线程异常与未确认取消都优先于普通取消，后续登记返回阻断。工作线程结束时负责清理，HTTP 超时不会提前移除任务。
- H3753 `cargo test --workspace --all-features --locked` 中 `http::query_lifecycle` 通过。使用实际 HTTP 服务和受控 TCP 握手，验证取消、超时、断连、重复 ID、占满后拒绝及释放后恢复。

按 [037c 双入口命令](../037c-explicit-permits/evidence.md) 运行的 10 项容器测试覆盖断连清理和会话恢复。`TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，含只取消所属连接、绑定核验与只读查询。

没有调整接收正文的并发预算，未测大规模慢请求。查询并发上限维持 2。
