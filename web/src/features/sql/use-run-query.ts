import { useCallback, useEffect, useRef, useState } from 'react';
import type { QueryResult } from '@/lib/api';
import { useExecuteQuery } from './queries';

export interface QueryRun {
  result: QueryResult | null;
  error: unknown;
  isRunning: boolean;
  /** 最近一次提交的 SQL 原文；结果留在仪表盘上时，组件存的就是它。 */
  sql: string;
  run: (sql: string) => void;
}

/**
 * 执行查询：结果留在页面状态里，所以切换身份不会自动重跑、也不会清掉上一份结果；
 * 运行期间的重复触发被忽略；每次尝试（成功、被拒绝、失败）结束后刷新执行历史。
 */
export function useRunQuery(): QueryRun {
  const execute = useExecuteQuery();
  const [result, setResult] = useState<QueryResult | null>(null);
  const [submitted, setSubmitted] = useState('');
  const runningRef = useRef(false);
  const executeRef = useRef(execute);

  useEffect(() => {
    executeRef.current = execute;
  });

  const run = useCallback((sql: string) => {
    if (runningRef.current) {
      return;
    }
    runningRef.current = true;
    setResult(null);
    setSubmitted(sql);
    executeRef.current.mutate(sql, {
      onSuccess: (data) => {
        setResult(data);
      },
      onSettled: () => {
        runningRef.current = false;
      },
    });
  }, []);

  return { result, error: execute.error, isRunning: execute.isPending, sql: submitted, run };
}
