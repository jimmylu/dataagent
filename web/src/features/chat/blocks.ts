import type { ChatEvent, ChatSqlResultEvent } from '@/lib/api';

/** 一轮消息里按事件顺序渲染的块；连续的文本分片合并成一个块。 */
export type TurnBlock =
  | { kind: 'text'; key: string; text: string }
  | { kind: 'agent'; key: string; agentId: string; name: string }
  | { kind: 'delegation_failed'; key: string; agentId: string }
  | {
      kind: 'sql_call';
      key: string;
      tool: string;
      sql: string;
      /** 可信资产调用的资产名称与传入的参数；普通 SQL 调用为空。 */
      asset: string;
      params: Record<string, unknown>;
    }
  | { kind: 'sql_result'; key: string; result: ChatSqlResultEvent }
  | { kind: 'error'; key: string; message: string };

export function toBlocks(events: readonly ChatEvent[]): TurnBlock[] {
  const blocks: TurnBlock[] = [];
  for (const event of events) {
    const key = String(event.seq);
    switch (event.type) {
      case 'text': {
        const last = blocks.at(-1);
        if (last?.kind === 'text') {
          blocks[blocks.length - 1] = { ...last, text: last.text + event.text };
        } else {
          blocks.push({ kind: 'text', key, text: event.text });
        }
        break;
      }
      case 'agent':
        blocks.push({ kind: 'agent', key, agentId: event.agent_id, name: event.name });
        break;
      case 'delegation_failed':
        blocks.push({ kind: 'delegation_failed', key, agentId: event.agent_id });
        break;
      case 'sql_call':
        blocks.push({
          kind: 'sql_call',
          key,
          tool: event.tool,
          sql: event.sql,
          asset: event.asset,
          params: event.params,
        });
        break;
      case 'sql_result':
        blocks.push({ kind: 'sql_result', key, result: event });
        break;
      case 'error':
        blocks.push({ kind: 'error', key, message: event.message });
        break;
    }
  }
  return blocks;
}
