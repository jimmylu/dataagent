import { useMemo } from 'react';
import { useCompletionQuery } from '@/features/catalog/queries';
import type { CompletionTable } from '@/lib/api';
import { buildSqlCompletion, type SqlCompletion } from './completion';

/**
 * 补全候选：当前身份可访问的全部表及其列，由一个接口一次取全，不受页面已加载内容的限制。
 * 候选对象只在内容变化时换新——编辑器的扩展按引用比较，引用不稳会反复重建编辑器状态。
 */
export function useSqlCompletion(): SqlCompletion {
  const completion = useCompletionQuery();
  const signature = JSON.stringify(completion.data ?? []);

  return useMemo(() => {
    const tables = JSON.parse(signature) as CompletionTable[];
    return buildSqlCompletion(tables);
  }, [signature]);
}
