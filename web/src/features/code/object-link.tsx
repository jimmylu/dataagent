import { Link } from '@tanstack/react-router';
import type { SurfacePath } from '@/app/routes';
import type { ResourceRef } from '@/lib/api';

interface ObjectRoute {
  to: SurfacePath;
  /** 地址里承载“当前选中对象”的查询参数名。 */
  param: string;
}

/** 资源类型 → 它所在的页面与对象参数；没有登记的类型只显示文字。 */
const OBJECT_ROUTES: Record<string, ObjectRoute> = {
  dashboard: { to: '/dashboards', param: 'id' },
  query: { to: '/sql', param: 'query' },
  table: { to: '/catalog', param: 'table' },
  agent: { to: '/agents', param: 'id' },
  chat: { to: '/chat', param: 'session' },
};

interface ObjectTarget {
  to: SurfacePath;
  search: Record<string, string>;
}

/**
 * 引用 → 它在页面上的地址。动作层给出的四种引用单独处理：
 * agent 草稿打开该 agent 的构建页面；评测带上所属 agent、评测页签与该次评测；
 * 策略只有一份，打开治理页面的策略页签；执行历史打开 SQL 工作区并定位到该条记录。
 * 缺少定位所需的信息时返回 null，只显示文字。
 */
function objectTarget(
  reference: ResourceRef,
  params: Record<string, unknown>,
): ObjectTarget | null {
  const id = reference.id;
  switch (reference.type) {
    case 'agent_draft':
      return id ? { to: '/agents', search: { id } } : null;
    case 'evaluation': {
      const agentId = typeof params.agent_id === 'string' ? params.agent_id : '';
      return id && agentId
        ? { to: '/agents', search: { id: agentId, tab: 'evaluations', evaluation: id } }
        : null;
    }
    case 'policy':
      return { to: '/governance', search: { tab: 'policy' } };
    case 'history':
      return id ? { to: '/sql', search: { history: id } } : null;
    default: {
      const route = OBJECT_ROUTES[reference.type];
      return route && id ? { to: route.to, search: { [route.param]: id } } : null;
    }
  }
}

export interface ObjectLinkProps {
  reference: ResourceRef;
  /** 引用所在步骤的入参；评测靠它拿到所属 agent。 */
  params?: Record<string, unknown>;
}

/** 步骤指向的对象：点击后跳到该对象所在的页面并选中它。 */
export function ObjectLink({ reference, params = {} }: ObjectLinkProps) {
  const target = objectTarget(reference, params);
  const label = `${reference.type} ${reference.id ?? ''}`.trim();

  if (!target) {
    return <span className="font-mono text-xs text-muted-foreground">{label}</span>;
  }

  return (
    <Link
      to={target.to}
      search={target.search}
      className="font-mono text-xs text-info underline underline-offset-2"
    >
      {label}
    </Link>
  );
}
