# 语义变更的验收

触发：修改函数、类型、聚合、查询绑定、IR改写或后端适配。

先列SQL、输入schema/data、语义profile、人工预期和错误合同；分别记录parser、planner、execution。优先覆盖NULL、空集、Decimal、整数除法、精确distinct、时区、别名和粒度。

同一逻辑查询比较各执行路径。远端失败、本地补偿、信息已丢失和未执行分别记录；HTTP200不等于查询成功。手写目标SQL不能证明自动编译器通过。

复用validation作为输入资产，不将其Python环境加入快速CI。Doris/Druid集成测试在适配器实现时加入；Presto按用户决定延后。数据库版本、配置和数据前提进入证据。
