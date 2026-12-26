import { type KeyboardEvent, type ReactNode, useRef } from 'react';
import { cn } from '@/lib/utils';

export type GovernanceTab = 'policy' | 'audit';

export const GOVERNANCE_TABS: readonly { id: GovernanceTab; label: string }[] = [
  { id: 'policy', label: '策略' },
  { id: 'audit', label: '审计日志' },
];

export function isGovernanceTab(value: unknown): value is GovernanceTab {
  return value === 'policy' || value === 'audit';
}

export function governanceTabLabel(tab: GovernanceTab): string {
  return GOVERNANCE_TABS.find((item) => item.id === tab)?.label ?? tab;
}

export interface GovernanceTabListProps {
  tab: GovernanceTab;
  onChange: (tab: GovernanceTab) => void;
}

/** 两个页签：策略与审计日志。左右方向键在页签之间切换。 */
export function GovernanceTabList({ tab, onChange }: GovernanceTabListProps) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);

  const onKeyDown = (event: KeyboardEvent, index: number): void => {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const next = (index + step + GOVERNANCE_TABS.length) % GOVERNANCE_TABS.length;
    onChange(GOVERNANCE_TABS[next].id);
    buttons.current[next]?.focus();
  };

  return (
    <div
      role="tablist"
      aria-label="治理页签"
      className="flex items-center gap-1 border-b border-border"
    >
      {GOVERNANCE_TABS.map((item, index) => {
        const selected = item.id === tab;
        return (
          <button
            key={item.id}
            ref={(element) => {
              buttons.current[index] = element;
            }}
            type="button"
            role="tab"
            id={`governance-tab-${item.id}`}
            aria-selected={selected}
            aria-controls={`governance-panel-${item.id}`}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(item.id)}
            onKeyDown={(event) => onKeyDown(event, index)}
            className={cn(
              '-mb-px border-b-2 border-transparent px-3 py-2 text-sm outline-none transition-colors',
              'text-muted-foreground hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring',
              selected && 'border-foreground text-foreground',
            )}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}

export interface GovernanceTabPanelProps {
  tab: GovernanceTab;
  children: ReactNode;
}

/** 页签对应的内容区：里面本身有可聚焦的控件，屏幕阅读器按页签名称找到它。 */
export function GovernanceTabPanel({ tab, children }: GovernanceTabPanelProps) {
  return (
    <section
      role="tabpanel"
      id={`governance-panel-${tab}`}
      aria-labelledby={`governance-tab-${tab}`}
      className="flex min-w-0 flex-col gap-4"
    >
      {children}
    </section>
  );
}
