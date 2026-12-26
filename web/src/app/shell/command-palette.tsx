import { useNavigate } from '@tanstack/react-router';
import { Bot, Database, FileCode2, LayoutDashboard } from 'lucide-react';
import type { ReactNode } from 'react';
import {
  useAgentDefinitionsQuery,
  useAgentsQuery,
  useDashboardsQuery,
  useQueriesQuery,
  useTablesQuery,
} from '@/app/queries';
import { productSurfaces, type SurfacePath } from '@/app/routes';
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from '@/components/ui/command';
import { useUiStore } from '../state/ui';

type ObjectTarget =
  | { to: '/catalog'; search: { table: string } }
  | { to: '/sql'; search: { query: string } }
  | { to: '/dashboards'; search: { id: string } }
  | { to: '/agents'; search: { id: string } };

interface ObjectGroup {
  heading: string;
  icon: ReactNode;
  items: { key: string; label: string; hint: string; value: string; target: ObjectTarget }[];
}

/** 打开已存在的对象：按对象类型跳到对应产品面，并把对象放进地址。 */
export function CommandPalette() {
  const open = useUiStore((state) => state.commandOpen);
  const setOpen = useUiStore((state) => state.setCommandOpen);
  const navigate = useNavigate();

  const tables = useTablesQuery();
  const queries = useQueriesQuery();
  const dashboards = useDashboardsQuery();
  const agents = useAgentsQuery();
  const definitions = useAgentDefinitionsQuery();

  const goToSurface = (path: SurfacePath): void => {
    setOpen(false);
    switch (path) {
      case '/chat':
        void navigate({ to: '/chat' });
        break;
      case '/sql':
        void navigate({ to: '/sql' });
        break;
      case '/dashboards':
        void navigate({ to: '/dashboards' });
        break;
      case '/catalog':
        void navigate({ to: '/catalog' });
        break;
      case '/agents':
        void navigate({ to: '/agents' });
        break;
      case '/governance':
        void navigate({ to: '/governance' });
        break;
    }
  };

  const goToObject = (target: ObjectTarget): void => {
    setOpen(false);
    switch (target.to) {
      case '/catalog':
        void navigate({ to: '/catalog', search: { table: target.search.table } });
        break;
      case '/sql':
        void navigate({ to: '/sql', search: { query: target.search.query } });
        break;
      case '/dashboards':
        void navigate({ to: '/dashboards', search: { id: target.search.id } });
        break;
      case '/agents':
        void navigate({ to: '/agents', search: { id: target.search.id } });
        break;
    }
  };

  const objectGroups: ObjectGroup[] = [
    {
      heading: '表',
      icon: <Database />,
      items: (tables.data ?? []).map((table) => ({
        key: table.name,
        label: table.name,
        hint: table.comment ?? '',
        value: `${table.name} ${table.comment ?? ''}`,
        target: { to: '/catalog', search: { table: table.name } },
      })),
    },
    {
      heading: '查询',
      icon: <FileCode2 />,
      items: (queries.data ?? []).map((query) => ({
        key: query.id,
        label: query.name,
        hint: query.id,
        value: `${query.name} ${query.id}`,
        target: { to: '/sql', search: { query: query.id } },
      })),
    },
    {
      heading: '仪表盘',
      icon: <LayoutDashboard />,
      items: (dashboards.data ?? []).map((dashboard) => ({
        key: dashboard.id,
        label: dashboard.title,
        hint: dashboard.id,
        value: `${dashboard.title} ${dashboard.id}`,
        target: { to: '/dashboards', search: { id: dashboard.id } },
      })),
    },
    {
      heading: 'Agent',
      icon: <Bot />,
      // 问数页可选的 agent 与构建器里的定义合并去重。
      items: [...(agents.data ?? []), ...(definitions.data ?? [])]
        .filter((agent, index, all) => all.findIndex((item) => item.id === agent.id) === index)
        .map((agent) => ({
          key: agent.id,
          label: agent.name,
          hint: agent.id,
          value: `${agent.name} ${agent.id} ${agent.description}`,
          target: { to: '/agents', search: { id: agent.id } },
        })),
    },
  ];

  return (
    <CommandDialog open={open} onOpenChange={setOpen}>
      <CommandInput placeholder="搜索产品面、表、查询、仪表盘或 agent" />
      <CommandList>
        <CommandEmpty>没有匹配结果</CommandEmpty>
        <CommandGroup heading="产品面">
          {productSurfaces.map((surface) => {
            const Icon = surface.icon;
            return (
              <CommandItem
                key={surface.id}
                value={`${surface.label} ${surface.path}`}
                onSelect={() => goToSurface(surface.path)}
              >
                <Icon />
                <span>{surface.label}</span>
                <CommandShortcut>{surface.path}</CommandShortcut>
              </CommandItem>
            );
          })}
        </CommandGroup>
        {objectGroups.map(
          (group) =>
            group.items.length > 0 && (
              <CommandGroup key={group.heading} heading={group.heading}>
                {group.items.map((item) => (
                  <CommandItem
                    key={item.key}
                    value={item.value}
                    onSelect={() => goToObject(item.target)}
                  >
                    {group.icon}
                    <span>{item.label}</span>
                    {item.hint && item.hint !== item.label && (
                      <CommandShortcut>{item.hint}</CommandShortcut>
                    )}
                  </CommandItem>
                ))}
              </CommandGroup>
            ),
        )}
      </CommandList>
    </CommandDialog>
  );
}
