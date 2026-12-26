import type { ReactNode } from 'react';
import type { ProductSurface } from '@/app/routes';
import { Badge } from '@/components/ui/badge';

export interface SurfacePageProps {
  surface: ProductSurface;
  /** 地址里选中的对象（表、查询、仪表盘或 agent 的标识）。 */
  selected?: string;
  children?: ReactNode;
}

/** 六个产品面共用的页面骨架：标题、说明、当前选中对象，下方是内容区。 */
export function SurfacePage({ surface, selected, children }: SurfacePageProps) {
  return (
    <div className="flex min-w-0 flex-col gap-4 p-6">
      <header className="flex flex-col gap-1">
        <div className="flex items-center gap-2">
          <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
          <Badge variant="outline">占位</Badge>
        </div>
        <p className="max-w-2xl text-xs leading-relaxed text-muted-foreground">
          {surface.description}
        </p>
        {selected && (
          <p className="text-xs text-muted-foreground">
            当前选中：<span className="font-mono text-foreground">{selected}</span>
          </p>
        )}
      </header>
      {children}
    </div>
  );
}
