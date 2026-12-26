import { Pencil, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { DashboardWidget, WidgetLayout, WidgetResult } from '@/lib/api';
import { cn } from '@/lib/utils';
import { WIDGET_TYPE_LABELS, WidgetBody } from './widget-view';

export const GRID_COLUMNS = 12;
/** 一行栅格的高度（像素）；组件高度 = 行数 × 行高。 */
const ROW_HEIGHT = 72;
const GAP = 12;

type DragMode = 'move' | 'resize';

interface DragState {
  widgetId: string;
  mode: DragMode;
  startX: number;
  startY: number;
  origin: WidgetLayout;
}

/** 布局框限制在 12 列网格内：整数、至少 1×1、不越界。 */
export function clampLayout(box: WidgetLayout): WidgetLayout {
  const w = Math.min(Math.max(Math.round(box.w), 1), GRID_COLUMNS);
  const h = Math.max(Math.round(box.h), 1);
  const x = Math.min(Math.max(Math.round(box.x), 0), GRID_COLUMNS - w);
  const y = Math.max(Math.round(box.y), 0);
  return { x, y, w, h };
}

/** 键盘可达的移动与缩放：每次一格。 */
const NUDGES: readonly { label: string; dx: number; dy: number; dw: number; dh: number }[] = [
  { label: '左移', dx: -1, dy: 0, dw: 0, dh: 0 },
  { label: '右移', dx: 1, dy: 0, dw: 0, dh: 0 },
  { label: '上移', dx: 0, dy: -1, dw: 0, dh: 0 },
  { label: '下移', dx: 0, dy: 1, dw: 0, dh: 0 },
  { label: '加宽', dx: 0, dy: 0, dw: 1, dh: 0 },
  { label: '变窄', dx: 0, dy: 0, dw: -1, dh: 0 },
  { label: '加高', dx: 0, dy: 0, dw: 0, dh: 1 },
  { label: '变矮', dx: 0, dy: 0, dw: 0, dh: -1 },
];

function sameLayout(a: WidgetLayout, b: WidgetLayout): boolean {
  return a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;
}

export interface WidgetGridProps {
  widgets: readonly DashboardWidget[];
  results: ReadonlyMap<string, WidgetResult>;
  fetching: boolean;
  editing: boolean;
  /** 组件上的重试：只重新执行这个组件的查询。 */
  onRetry: (widget: DashboardWidget) => void;
  /** 放手或按了键盘控件后提交：只带改动过的组件的布局。 */
  onCommitLayout: (changed: Record<string, WidgetLayout>) => void;
  onEditWidget: (widget: DashboardWidget) => void;
  onDeleteWidget: (widget: DashboardWidget) => void;
}

/**
 * 12 列栅格上的组件：查看时只渲染，编辑时可以拖拽移动、拖拽缩放，
 * 也可以用键盘可达的按钮一格一格地移动与缩放；放手时提交布局。
 */
export function WidgetGrid({
  widgets,
  results,
  fetching,
  editing,
  onRetry,
  onCommitLayout,
  onEditWidget,
  onDeleteWidget,
}: WidgetGridProps) {
  const gridRef = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [draft, setDraft] = useState<Record<string, WidgetLayout>>({});
  // 放手时要用最新的草稿，事件监听里读不到最新一次渲染的状态。
  const draftRef = useRef<Record<string, WidgetLayout>>({});

  const commit = useCallback(
    (changed: Record<string, WidgetLayout>) => {
      onCommitLayout(changed);
    },
    [onCommitLayout],
  );

  useEffect(() => {
    if (!drag) {
      return;
    }
    const apply = (event: PointerEvent): void => {
      const rect = gridRef.current?.getBoundingClientRect();
      const columnWidth = rect && rect.width > 0 ? (rect.width + GAP) / GRID_COLUMNS : 0;
      const rowHeight = ROW_HEIGHT + GAP;
      const dx = columnWidth > 0 ? Math.round((event.clientX - drag.startX) / columnWidth) : 0;
      const dy = Math.round((event.clientY - drag.startY) / rowHeight);
      const next =
        drag.mode === 'move'
          ? clampLayout({
              ...drag.origin,
              x: drag.origin.x + dx,
              y: drag.origin.y + dy,
            })
          : clampLayout({
              ...drag.origin,
              w: drag.origin.w + dx,
              h: drag.origin.h + dy,
            });
      const merged = { ...draftRef.current, [drag.widgetId]: next };
      draftRef.current = merged;
      setDraft(merged);
    };
    const finish = (): void => {
      const changed = draftRef.current;
      draftRef.current = {};
      setDraft({});
      setDrag(null);
      if (Object.keys(changed).length > 0) {
        commit(changed);
      }
    };
    window.addEventListener('pointermove', apply);
    window.addEventListener('pointerup', finish);
    window.addEventListener('pointercancel', finish);
    return () => {
      window.removeEventListener('pointermove', apply);
      window.removeEventListener('pointerup', finish);
      window.removeEventListener('pointercancel', finish);
    };
  }, [drag, commit]);

  const startDrag = (
    event: React.PointerEvent<HTMLElement>,
    widget: DashboardWidget,
    mode: DragMode,
  ): void => {
    if (!editing) {
      return;
    }
    event.preventDefault();
    draftRef.current = {};
    setDraft({});
    setDrag({
      widgetId: widget.id,
      mode,
      startX: event.clientX,
      startY: event.clientY,
      origin: widget.layout,
    });
  };

  const nudge = (widget: DashboardWidget, delta: (typeof NUDGES)[number]): void => {
    const next = clampLayout({
      x: widget.layout.x + delta.dx,
      y: widget.layout.y + delta.dy,
      w: widget.layout.w + delta.dw,
      h: widget.layout.h + delta.dh,
    });
    if (!sameLayout(next, widget.layout)) {
      commit({ [widget.id]: next });
    }
  };

  return (
    <div
      ref={gridRef}
      className={cn('grid gap-3', drag && 'select-none')}
      style={{
        gridTemplateColumns: `repeat(${GRID_COLUMNS}, minmax(0, 1fr))`,
        gridAutoRows: `${ROW_HEIGHT}px`,
      }}
    >
      {widgets.map((widget) => {
        const box = draft[widget.id] ?? widget.layout;
        return (
          <section
            key={widget.id}
            aria-label={widget.title}
            data-widget-id={widget.id}
            className="relative flex min-w-0 flex-col overflow-hidden rounded-lg border border-border bg-card"
            style={{
              gridColumn: `${box.x + 1} / span ${box.w}`,
              gridRow: `${box.y + 1} / span ${box.h}`,
            }}
          >
            <header className="flex shrink-0 items-center gap-2 border-b border-border px-3 py-2">
              <h3 className="truncate text-sm font-medium">{widget.title}</h3>
              <Badge variant="outline">{WIDGET_TYPE_LABELS[widget.type]}</Badge>
              {editing && (
                <div className="ml-auto flex shrink-0 items-center gap-1">
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={`修改组件 ${widget.title}`}
                    onClick={() => onEditWidget(widget)}
                  >
                    <Pencil />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={`删除组件 ${widget.title}`}
                    onClick={() => onDeleteWidget(widget)}
                  >
                    <Trash2 />
                  </Button>
                </div>
              )}
            </header>

            {editing && (
              <div className="flex shrink-0 flex-wrap items-center gap-1 border-b border-border px-2 py-1">
                <div
                  data-slot="drag-handle"
                  title="拖动以移动"
                  aria-hidden="true"
                  onPointerDown={(event) => startDrag(event, widget, 'move')}
                  className="cursor-move touch-none rounded-sm px-1 text-xs text-muted-foreground select-none hover:bg-accent"
                >
                  拖动
                </div>
                {NUDGES.map((delta) => {
                  const next = clampLayout({
                    x: widget.layout.x + delta.dx,
                    y: widget.layout.y + delta.dy,
                    w: widget.layout.w + delta.dw,
                    h: widget.layout.h + delta.dh,
                  });
                  return (
                    <Button
                      key={delta.label}
                      variant="ghost"
                      size="sm"
                      aria-label={`${delta.label} ${widget.title}`}
                      disabled={sameLayout(next, widget.layout)}
                      onClick={() => nudge(widget, delta)}
                    >
                      {delta.label}
                    </Button>
                  );
                })}
              </div>
            )}

            <div className="min-h-0 flex-1 overflow-auto p-3">
              <WidgetBody
                widget={widget}
                result={results.get(widget.id)}
                fetching={fetching}
                onRetry={() => onRetry(widget)}
              />
            </div>

            {editing && (
              <div
                data-slot="resize-handle"
                title="拖动以调整大小"
                aria-hidden="true"
                onPointerDown={(event) => startDrag(event, widget, 'resize')}
                className="absolute right-0 bottom-0 size-3 cursor-nwse-resize touch-none border-t border-l border-border bg-muted"
              />
            )}
          </section>
        );
      })}
    </div>
  );
}
