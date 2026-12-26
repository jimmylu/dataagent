import { useRouter, useSearch } from '@tanstack/react-router';
import { useState } from 'react';
import { useAgentDefinitionsQuery } from '@/app/queries';
import { getSurface } from '@/app/routes';
import { EmptyState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { AgentDetail } from '@/features/agents/agent-detail';
import { AgentList } from '@/features/agents/agent-list';
import { NewAgentDialog } from '@/features/agents/new-agent-dialog';
import { agentsPageContext } from '@/features/agents/page-context';
import { useAgentEditor } from '@/features/agents/use-agent-editor';
import { usePageContext } from '@/features/code/page-context';

/** Agent 构建器：已注册的 agent 列表，以及选中 agent 的定义表单与评测。 */
export function AgentsPage() {
  const surface = getSurface('agents');
  const router = useRouter();
  const { id, tab, evaluation } = useSearch({ from: '/agents' });
  const definitions = useAgentDefinitionsQuery();
  const editor = useAgentEditor(id ?? null);
  const [newOpen, setNewOpen] = useState(false);

  usePageContext(agentsPageContext(id, definitions.data, editor));

  const select = (agentId: string | null): void => {
    void router.navigate({ to: '/agents', search: agentId ? { id: agentId } : {} });
  };

  return (
    <div className="flex min-w-0 flex-col gap-4 p-6">
      <header className="flex items-center gap-3">
        <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
        <p className="max-w-2xl truncate text-xs text-muted-foreground">{surface.description}</p>
        <Button size="sm" className="ml-auto" onClick={() => setNewOpen(true)}>
          新建 Agent
        </Button>
      </header>

      <Card>
        <CardContent>
          <AgentList
            query={definitions}
            selectedId={id ?? null}
            onSelect={(agentId) => select(agentId)}
            onDeleted={(agentId) => {
              if (agentId === id) {
                select(null);
              }
            }}
          />
        </CardContent>
      </Card>

      {id ? (
        <AgentDetail key={id} editor={editor} tab={tab} evaluation={evaluation} />
      ) : (
        <EmptyState
          title="选择一个 Agent"
          description="从上方列表选择一个 Agent 查看与编辑它的定义，或新建一个。"
        />
      )}

      <NewAgentDialog
        open={newOpen}
        onOpenChange={setNewOpen}
        definitions={definitions.data ?? []}
        onCreated={(agentId) => select(agentId)}
      />
    </div>
  );
}
