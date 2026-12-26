import { useEffect, useRef } from 'react';
import type { CodeStep } from '@/lib/api';

type StepListener = (step: CodeStep) => void;

const listeners = new Set<StepListener>();

/** 把一个步骤交给正在监听它的页面。 */
export function emitCodeStep(step: CodeStep): void {
  for (const listener of [...listeners]) {
    listener(step);
  }
}

/**
 * 页面监听 Genie Code 的步骤。动作完成时，页面从步骤里取出动作返回的数据来更新自己的内容：
 * SQL 工作区据此把生成的 SQL 放进编辑器。
 *
 * 监听器通过 ref 调用：页面每次渲染都可以传新的闭包，不用为此重新订阅。
 */
export function useCodeSteps(listener: StepListener): void {
  const ref = useRef(listener);

  useEffect(() => {
    ref.current = listener;
  });

  useEffect(() => {
    const current: StepListener = (step) => ref.current(step);
    listeners.add(current);
    return () => {
      listeners.delete(current);
    };
  }, []);
}
