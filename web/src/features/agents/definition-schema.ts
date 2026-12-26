import { z } from 'zod';
import type { AgentDefinition } from '@/lib/api';

/**
 * 定义表单的形状校验：必填、类型与数组元素。
 *
 * 表是否存在、SQL 是否只读、参数与占位符是否一致这类业务规则仍以服务端为准：
 * 服务端返回的字段级 422 由 `useAgentEditor` 映射回对应字段。
 */
export const definitionSchema: z.ZodType<AgentDefinition, AgentDefinition> = z.object({
  id: z.string(),
  name: z.string().min(1, '名称不能为空'),
  description: z.string().min(1, '描述不能为空'),
  tables: z.array(z.string()).min(1, '至少要有一张表'),
  knowledge_store: z.object({
    synonyms: z.record(z.string(), z.string()),
    joins: z.array(z.object({ left: z.string(), right: z.string() })),
    sql_expressions: z.record(z.string(), z.string()),
    column_values: z.record(z.string(), z.array(z.string())),
  }),
  instructions: z.string(),
  example_sql: z.array(z.object({ question: z.string(), sql: z.string() })),
  trusted_assets: z.array(
    z.object({
      name: z.string(),
      description: z.string(),
      parameters: z.array(z.object({ name: z.string(), type: z.string(), required: z.boolean() })),
      sql: z.string(),
    }),
  ),
  benchmarks: z.array(z.object({ question: z.string(), expected_sql: z.string().nullable() })),
});
