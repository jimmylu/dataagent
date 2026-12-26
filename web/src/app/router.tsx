import {
  createRootRoute,
  createRoute,
  createRouter,
  type RouterHistory,
  redirect,
} from '@tanstack/react-router';
import { FILTER_PARAM_PREFIX } from '@/features/dashboards/filter-search';
import { AgentsPage } from '@/pages/agents';
import { CatalogPage } from '@/pages/catalog';
import { ChatPage } from '@/pages/chat';
import { DashboardsPage } from '@/pages/dashboards';
import { GovernancePage } from '@/pages/governance';
import { NotFoundPage } from '@/pages/not-found';
import { SqlPage } from '@/pages/sql';
import { AppShell } from './shell/app-shell';

type SearchInput = Record<string, unknown>;

/**
 * 校验“当前选中对象”的查询参数：只保留非空字符串，其余丢弃。
 * 返回的是可选键，链接与跳转不带参数时不需要显式传 search。
 */
function optionalSearchParam<K extends string>(key: K) {
  return (search: SearchInput): Partial<Record<K, string>> => {
    const value = search[key];
    return typeof value === 'string' && value.length > 0
      ? ({ [key]: value } as Record<K, string>)
      : {};
  };
}

/** 仪表盘筛选值：每个已应用的筛选一个 `f_<参数名>`，值按字符串存。 */
function filterSearchParams(search: SearchInput): Record<string, string> {
  const filters: Record<string, string> = {};
  for (const [key, value] of Object.entries(search)) {
    if (key.startsWith(FILTER_PARAM_PREFIX) && typeof value === 'string' && value.length > 0) {
      filters[key] = value;
    }
  }
  return filters;
}

const rootRoute = createRootRoute({
  component: AppShell,
  notFoundComponent: NotFoundPage,
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/',
  beforeLoad: () => {
    throw redirect({ to: '/chat' });
  },
});

const chatRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/chat',
  // session：定位到会话；q：从目录页带过来、预填进输入框的问题。
  validateSearch: (search) => ({
    ...optionalSearchParam('session')(search),
    ...optionalSearchParam('q')(search),
  }),
  component: ChatPage,
});

const sqlRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/sql',
  // query：定位到已保存的查询；history：定位到一条执行历史。
  validateSearch: (search) => ({
    ...optionalSearchParam('query')(search),
    ...optionalSearchParam('history')(search),
  }),
  component: SqlPage,
});

const dashboardsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/dashboards',
  // id：定位到仪表盘；f_<筛选参数名>：已应用的筛选值。
  validateSearch: (search) => ({
    ...optionalSearchParam('id')(search),
    ...filterSearchParams(search),
  }),
  component: DashboardsPage,
});

const catalogRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/catalog',
  validateSearch: optionalSearchParam('table'),
  component: CatalogPage,
});

const agentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/agents',
  // id：定位到 agent；tab / evaluation：定位到它的评测页签与某次评测。
  validateSearch: (search) => ({
    ...optionalSearchParam('id')(search),
    ...optionalSearchParam('tab')(search),
    ...optionalSearchParam('evaluation')(search),
  }),
  component: AgentsPage,
});

const governanceRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/governance',
  validateSearch: optionalSearchParam('tab'),
  component: GovernancePage,
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  chatRoute,
  sqlRoute,
  dashboardsRoute,
  catalogRoute,
  agentsRoute,
  governanceRoute,
]);

export function createAppRouter(history?: RouterHistory) {
  return createRouter({
    routeTree,
    history,
    defaultPreload: 'intent',
  });
}

export type AppRouter = ReturnType<typeof createAppRouter>;

declare module '@tanstack/react-router' {
  interface Register {
    router: AppRouter;
  }
}
