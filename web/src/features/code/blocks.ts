import type { CodeEvent, CodeStep } from '@/lib/api';

export type CodeBlock =
  | { kind: 'text'; key: string; text: string }
  | { kind: 'step'; key: string; step: CodeStep }
  | { kind: 'error'; key: string; message: string };

/**
 * 一轮的事件日志 → 面板上的块：连续的文本合成一段，步骤按首次出现的位置排。
 * 步骤显示的是它的最新状态：事件日志里先有“开始”再有“完成”，
 * 而确认、取消、撤销只改对话文档里的步骤，所以以 `steps` 里的那份为准。
 */
export function toCodeBlocks(
  events: readonly CodeEvent[],
  steps: readonly CodeStep[],
): CodeBlock[] {
  const latest = new Map(steps.map((step) => [step.id, step]));
  const blocks: CodeBlock[] = [];
  const seen = new Set<string>();

  for (const event of events) {
    if (event.type === 'text') {
      const last = blocks.at(-1);
      if (last?.kind === 'text') {
        last.text += event.text;
      } else {
        blocks.push({ kind: 'text', key: `text-${event.seq}`, text: event.text });
      }
      continue;
    }
    if (event.type === 'error') {
      blocks.push({ kind: 'error', key: `error-${event.seq}`, message: event.message });
      continue;
    }
    if (event.type === 'step' && !seen.has(event.step.id)) {
      seen.add(event.step.id);
      blocks.push({
        kind: 'step',
        key: `step-${event.step.id}`,
        step: latest.get(event.step.id) ?? event.step,
      });
    }
  }
  return blocks;
}
