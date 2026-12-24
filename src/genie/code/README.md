# Genie Code（占位）

Genie Code 是面向开发者的编码助手，对应 Deep Agents 的 `deepagents-code`（`dcode`）产品线。
本轮不实现，这里只记录将来接入时要补的能力：

- 仓库上下文：把代码库结构、构建与测试命令、编码规范注入系统提示。
- 数据平台元数据：接入 Unity Catalog 式的目录、血缘和权限，让生成的代码引用真实存在的表。
- 工具审批：对写文件、执行命令等高风险工具做人工确认（Deep Agents 的 `interrupt_on`）。
- 与 Genie Agents 的衔接：把验证过的 SQL 沉淀为可信资产或示例 SQL。

在此之前，本目录不导出任何模块。
