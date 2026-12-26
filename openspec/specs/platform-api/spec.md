# platform-api Specification

## Purpose

平台 HTTP 接口的跨页面约定：统一错误体适用于哪些接口、已有接口如何保持兼容，以及应用启动时示例数据的写入。

## Requirements

### Requirement: 统一错误体
平台接口（`/api/v1/` 下除已有接口外的全部路径）出错时 SHALL 返回统一错误体 `{"error": {"code", "message", "details"}}`，并使用对应的 HTTP 状态码。

#### Scenario: 请求校验失败
- **WHEN** 平台接口收到不符合请求体的请求
- **THEN** 返回 422，响应体为统一错误体，`code` 标识校验失败，`details` 指出出错的字段

#### Scenario: 资源不存在
- **WHEN** 平台接口请求的对象不存在
- **THEN** 返回 404，响应体为统一错误体

#### Scenario: 方法不匹配
- **WHEN** 平台接口的路径存在但请求方法未登记
- **THEN** 返回 405，响应体为统一错误体

#### Scenario: 未预期的错误
- **WHEN** 平台接口在处理请求时抛出未预期的异常
- **THEN** 返回 500，响应体为统一错误体，不包含堆栈

### Requirement: 已有接口兼容
`/api/v1/agents` 及其子路径、`/api/v1/one/ask` 这 5 个已有接口 SHALL 保持变更前的错误响应：接口自身抛出的错误返回 `{"error": {"code", "message"}}`，框架产生的错误返回框架默认的错误体。

#### Scenario: 已有接口自身抛出的错误
- **WHEN** `/api/v1/one/ask` 收到未知身份或无权访问的 agent
- **THEN** 返回 401 或 403，响应体是 `{"error": {"code", "message"}}`，不含 `details`

#### Scenario: 已有接口请求校验失败
- **WHEN** `/api/v1/one/ask` 收到缺少 `question` 字段的请求
- **THEN** 返回 422，响应体是框架默认的 `{"detail": [...]}` 形式

#### Scenario: 已有接口路径或方法不存在
- **WHEN** 请求 `/api/v1/agents` 下未登记的路径，或用未登记的方法请求已有路径
- **THEN** 返回 404 或 405，响应体是框架默认的 `{"detail": ...}` 形式

#### Scenario: 已有接口未预期的错误
- **WHEN** 已有接口在处理请求时抛出未预期的异常
- **THEN** 返回 500，响应体是框架默认的错误体

#### Scenario: 平台接口不受影响
- **WHEN** 平台接口（如 `/api/v1/agent-definitions`、`/api/v1/queries`）出错
- **THEN** 仍返回统一错误体

### Requirement: 首次启动写入示例
创建应用时 SHALL 在工作区首次启动时写入示例数据；已写入过的工作区不重复写入，且创建应用时可关闭写入。

#### Scenario: 首次启动
- **WHEN** 应用在没有任何示例数据的工作区上启动
- **THEN** 工作区中出现示例查询与示例仪表盘

#### Scenario: 再次启动
- **WHEN** 应用在同一工作区上再次启动
- **THEN** 示例数据不被重复写入，用户对示例数据的修改保持不变

#### Scenario: 关闭示例数据
- **WHEN** 以关闭示例数据的方式创建应用
- **THEN** 工作区中不出现示例数据
