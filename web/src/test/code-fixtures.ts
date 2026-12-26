import type { ActionDescription } from '@/lib/api';

/** 按后端契约构造的动作说明；字段名与 `ActionRegistry.describe` 一致。 */
export function actionDescription(
  overrides: Partial<ActionDescription> & Pick<ActionDescription, 'name'>,
): ActionDescription {
  return {
    page: 'dashboards',
    description: '重命名仪表盘',
    params_schema: {
      type: 'object',
      properties: { dashboard_id: { type: 'string' }, title: { type: 'string' } },
      required: ['dashboard_id', 'title'],
    },
    destructive: false,
    mutates: true,
    ...overrides,
  };
}
