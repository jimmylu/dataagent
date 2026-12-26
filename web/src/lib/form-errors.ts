/** React Hook Form 错误对象上的内部字段：不是子字段的错误，不参与成组收集。 */
const FORM_INTERNALS = new Set(['ref', 'types']);

/** React Hook Form 的字段错误节点里的说明；没有说明时为空。 */
export function messagesOf(error: unknown): string[] {
  if (!error || typeof error !== 'object' || !('message' in error)) {
    return [];
  }
  const { message } = error as { message: unknown };
  return typeof message === 'string' && message.length > 0 ? [message] : [];
}

/** 一个节点下面所有层级的字段错误说明（跳过 RHF 的内部字段），用于成组显示。 */
export function messagesUnder(node: unknown): string[] {
  if (Array.isArray(node)) {
    return node.flatMap(messagesUnder);
  }
  if (!node || typeof node !== 'object') {
    return [];
  }
  const record = node as Record<string, unknown>;
  return [
    ...messagesOf(record),
    ...Object.entries(record)
      .filter(([key]) => !FORM_INTERNALS.has(key))
      .flatMap(([, value]) => messagesUnder(value)),
  ];
}
