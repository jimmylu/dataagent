import { Link } from '@tanstack/react-router';
import { PanelLeftClose, PanelLeftOpen, Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { cn } from '@/lib/utils';
import { type ProductSurface, productSurfaces } from '../routes';
import { useUiStore } from '../state/ui';

interface SidebarProps {
  collapsed: boolean;
  /** 窗口太窄：图标栏是强制的，折叠开关点了也不会有变化，不显示。 */
  forced: boolean;
}

export function Sidebar({ collapsed, forced }: SidebarProps) {
  const setSidebarCollapsed = useUiStore((state) => state.setSidebarCollapsed);

  return (
    <nav
      aria-label="主导航"
      data-collapsed={collapsed}
      className={cn(
        'flex shrink-0 flex-col border-r border-border bg-card',
        collapsed ? 'w-12' : 'w-52',
      )}
    >
      <div
        className={cn(
          'flex h-12 shrink-0 items-center gap-2 border-b border-border',
          collapsed ? 'justify-center px-0' : 'px-3',
        )}
      >
        <Sparkles className="size-4 shrink-0 text-foreground" />
        {!collapsed && <span className="text-sm font-semibold tracking-tight">Genie</span>}
      </div>

      <ul className="flex flex-1 flex-col gap-0.5 overflow-y-auto p-2">
        {productSurfaces.map((surface) => (
          <li key={surface.id}>
            <NavItem surface={surface} collapsed={collapsed} />
          </li>
        ))}
      </ul>

      {!forced && (
        <div className="shrink-0 border-t border-border p-2">
          <Button
            variant="ghost"
            size={collapsed ? 'icon' : 'sm'}
            className={cn(!collapsed && 'w-full justify-start')}
            aria-label={collapsed ? '展开导航' : '折叠导航'}
            onClick={() => setSidebarCollapsed(!collapsed)}
          >
            {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
            {!collapsed && <span>折叠导航</span>}
          </Button>
        </div>
      )}
    </nav>
  );
}

interface NavItemProps {
  surface: ProductSurface;
  collapsed: boolean;
}

function NavItem({ surface, collapsed }: NavItemProps) {
  const Icon = surface.icon;
  const link = (
    <Link
      to={surface.path}
      aria-label={collapsed ? surface.label : undefined}
      className={cn(
        'flex h-control items-center gap-2 rounded-md px-2 text-sm text-muted-foreground transition-colors',
        'hover:bg-accent hover:text-foreground',
        'data-[status=active]:bg-accent data-[status=active]:text-foreground',
        collapsed && 'justify-center px-0',
      )}
    >
      <Icon className="size-4 shrink-0" />
      {!collapsed && <span className="truncate">{surface.label}</span>}
    </Link>
  );

  if (!collapsed) {
    return link;
  }

  return (
    <Tooltip>
      <TooltipTrigger asChild>{link}</TooltipTrigger>
      <TooltipContent side="right">{surface.label}</TooltipContent>
    </Tooltip>
  );
}
