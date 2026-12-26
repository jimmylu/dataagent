import { useNavigate, useSearch } from '@tanstack/react-router';
import { AlertTriangle } from 'lucide-react';
import { useEffect, useState } from 'react';
import { getSurface } from '@/app/routes';
import { LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { usePageContext } from '@/features/code/page-context';
import { AuditPanel } from '@/features/governance/audit-panel';
import { GovernanceBoundary } from '@/features/governance/boundary';
import type { EffectPreviewValue } from '@/features/governance/effect-preview';
import { PolicyTab } from '@/features/governance/policy-tab';
import { usePolicyQuery } from '@/features/governance/queries';
import {
  type GovernanceTab,
  GovernanceTabList,
  GovernanceTabPanel,
  governanceTabLabel,
  isGovernanceTab,
} from '@/features/governance/tabs';

/** 治理：策略（用户、组与数据规则）与审计日志两个页签。 */
export function GovernancePage() {
  const surface = getSurface('governance');
  const { tab: tabParam } = useSearch({ from: '/governance' });
  const navigate = useNavigate();
  const [tab, setTab] = useState<GovernanceTab>(isGovernanceTab(tabParam) ? tabParam : 'policy');
  const [preview, setPreview] = useState<EffectPreviewValue | null>(null);
  const [selectedGroup, setSelectedGroup] = useState<string | null>(null);
  const policy = usePolicyQuery();
  const saved = policy.data?.policy;

  // 地址里的 ?tab= 变了（站内跳转、后退）时跟随它。
  useEffect(() => {
    if (isGovernanceTab(tabParam)) {
      setTab(tabParam);
    }
  }, [tabParam]);

  const selectTab = (next: GovernanceTab): void => {
    setTab(next);
    void navigate({ to: '/governance', search: { tab: next }, replace: true });
  };

  const selected = selectedGroup !== null && saved?.groups[selectedGroup] !== undefined;

  usePageContext({
    page: 'governance',
    title: governanceTabLabel(tab),
    selection: selected ? { type: 'policy_group', id: selectedGroup as string } : undefined,
    summary: {
      tab,
      ...(saved
        ? { users: Object.keys(saved.users).length, groups: Object.keys(saved.groups).length }
        : {}),
      ...(preview ? { preview: { user_id: preview.userId, table: preview.table } } : {}),
    },
  });

  return (
    <div className="flex min-w-0 flex-col gap-4 p-6">
      <header className="flex flex-col gap-1">
        <div className="flex items-center gap-2">
          <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
          {policy.data?.demo && <Badge variant="warning">演示级</Badge>}
        </div>
        <p className="max-w-2xl text-xs leading-relaxed text-muted-foreground">
          {surface.description}
        </p>
        {policy.data?.notice && (
          <p className="mt-1 flex max-w-3xl items-start gap-2 rounded-md border border-warning/40 bg-warning/5 px-3 py-2 text-xs leading-relaxed text-muted-foreground">
            <AlertTriangle aria-hidden="true" className="mt-0.5 size-3.5 shrink-0 text-warning" />
            <span>{policy.data.notice}</span>
          </p>
        )}
      </header>

      <GovernanceTabList tab={tab} onChange={selectTab} />

      {tab === 'policy' ? (
        <GovernanceTabPanel tab="policy">
          <GovernanceBoundary query={policy} loading={<LoadingState variant="list" rows={4} />}>
            {(envelope) => (
              <PolicyTab
                envelope={envelope}
                preview={preview}
                onPreview={setPreview}
                selectedGroup={selected ? selectedGroup : null}
                onSelectGroup={setSelectedGroup}
              />
            )}
          </GovernanceBoundary>
        </GovernanceTabPanel>
      ) : (
        <GovernanceTabPanel tab="audit">
          <AuditPanel />
        </GovernanceTabPanel>
      )}
    </div>
  );
}
