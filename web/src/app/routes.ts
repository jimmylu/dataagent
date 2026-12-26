import {
  Bot,
  Database,
  LayoutDashboard,
  MessageSquare,
  ShieldCheck,
  SquareTerminal,
} from 'lucide-react';
import type { ComponentType } from 'react';

export type SurfaceId = 'chat' | 'sql' | 'dashboards' | 'catalog' | 'agents' | 'governance';

export type SurfacePath = '/chat' | '/sql' | '/dashboards' | '/catalog' | '/agents' | '/governance';

export interface ProductSurface {
  id: SurfaceId;
  path: SurfacePath;
  label: string;
  description: string;
  icon: ComponentType<{ className?: string }>;
  /** 地址里承载“当前选中对象”的查询参数名；没有对象的产品面为空。 */
  objectParam?: string;
}

export const productSurfaces: readonly ProductSurface[] = [
  {
    id: 'chat',
    path: '/chat',
    label: '问数',
    description: '用自然语言向 Genie One 或某个 Genie Agent 提问，得到 SQL、结果与图表。',
    icon: MessageSquare,
  },
  {
    id: 'sql',
    path: '/sql',
    label: 'SQL 工作区',
    description: '编写、运行并保存只读 SQL，结果按当前身份的数据权限返回。',
    icon: SquareTerminal,
    objectParam: 'query',
  },
  {
    id: 'dashboards',
    path: '/dashboards',
    label: '仪表盘',
    description: '把查询结果组织成可刷新的看板，支持筛选与布局调整。',
    icon: LayoutDashboard,
    objectParam: 'id',
  },
  {
    id: 'catalog',
    path: '/catalog',
    label: '数据目录',
    description: '浏览库、表、列与样例行，样例同样受行过滤与列掩码约束。',
    icon: Database,
    objectParam: 'table',
  },
  {
    id: 'agents',
    path: '/agents',
    label: 'Agent 构建器',
    description: '配置 Genie Agent 的定义、示例与可信资产，并运行评测。',
    icon: Bot,
    objectParam: 'id',
  },
  {
    id: 'governance',
    path: '/governance',
    label: '治理',
    description: '编辑用户与组的数据策略，查看审计日志。演示级：任何用户都可编辑策略。',
    icon: ShieldCheck,
  },
];

export function getSurface(id: SurfaceId): ProductSurface {
  const surface = productSurfaces.find((item) => item.id === id);
  if (!surface) {
    throw new Error(`未知的产品面：${id}`);
  }
  return surface;
}

export function surfaceByPath(pathname: string): ProductSurface | undefined {
  return productSurfaces.find((surface) => surface.path === pathname);
}
