import { z } from 'zod';
import type { PolicyDocument } from '@/lib/api';

const required = (message: string) => z.string().min(1, message);

/**
 * 策略文档的形状校验：必填、类型与数组元素。
 *
 * 表是否存在、SQL 是否是合法表达式、组名与用户名是否合规、是否引用了不存在的组，
 * 这些业务规则仍以服务端为准：保存被拒绝时，字段级 422 由 `usePolicyForm` 映射回对应字段。
 */
export const policySchema: z.ZodType<PolicyDocument, PolicyDocument> = z.object({
  users: z.record(z.string(), z.object({ groups: z.array(z.string()) })),
  groups: z.record(
    z.string(),
    z.object({
      tables: z.array(z.string()),
      row_filters: z.array(
        z.object({ table: required('表不能为空'), sql: required('SQL 表达式不能为空') }),
      ),
      column_masks: z.array(
        z.object({
          table: required('表不能为空'),
          column: required('列不能为空'),
          sql: required('SQL 表达式不能为空'),
        }),
      ),
    }),
  ),
});

/** 新增用户：用户名必填，所属组是组名列表。 */
export const newUserSchema = z.object({
  name: z.string().trim().min(1, '请输入用户名'),
  groups: z.array(z.string()),
});

/** 新增组：组名必填。 */
export const newGroupSchema = z.object({ name: z.string().trim().min(1, '请输入组名') });

/** 新增表权限：表名或通配模式必填。 */
export const newTableSchema = z.object({
  table: z.string().trim().min(1, '请输入表名或通配模式'),
});
