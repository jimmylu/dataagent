import type { AgentDefinitionSummary, CodePageContext } from '@/lib/api';
import type { AgentEditor } from './use-agent-editor';

/**
 * 登记给 Genie Code 的页面上下文：已注册的 agent，以及正在编辑的 agent 与草稿摘要。
 * 摘要只给计数与来源；定义全文由 Genie Code 用 `agent.get_definition` 自己取。
 */
export function agentsPageContext(
  agentId: string | undefined,
  definitions: readonly AgentDefinitionSummary[] | undefined,
  editor: AgentEditor,
): CodePageContext {
  const server = agentId ? editor.server : null;
  const editing = server?.definition ?? null;
  return {
    page: 'agents',
    title: agentId ? editing?.name || undefined : undefined,
    selection: agentId ? { type: 'agent', id: agentId } : undefined,
    summary: definitions
      ? {
          agents: definitions.map(({ id, name, accessible }) => ({ id, name, accessible })),
          ...(agentId && server && editing
            ? {
                agent: {
                  id: agentId,
                  name: editing.name,
                  source: server.source,
                  tables: editing.tables,
                  example_count: editing.example_sql.length,
                  trusted_asset_count: editing.trusted_assets.length,
                  benchmark_count: editing.benchmarks.length,
                  unsaved_changes: editor.hasUnsaved,
                },
              }
            : {}),
        }
      : undefined,
  };
}
