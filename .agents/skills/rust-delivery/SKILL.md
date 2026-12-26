---
name: rust-delivery
description: 实现或修复本项目Rust API、CLI及内部模块时使用，按规格交付可验证的小切片。
---

读取对应spec与docs/engineering/rust.md。

1. 运行相关已有测试，建立基线；新增行为先得到正确原因的失败测试。
2. 实现最小切片，保持模块依赖方向，不实现未授权的UI或管理功能。
3. 新依赖说明用途并更新Cargo.lock；错误使用Result，资源有明确释放路径。
4. 运行python3 scripts/check.py；失败时修复原因。涉及后端语义时读取semantic-parity技能。
5. 更新任务与evidence，写明实际命令、结果、环境限制。

完成标准：验收项、测试和证据逐项对应；远端CI未运行则明确说明。
