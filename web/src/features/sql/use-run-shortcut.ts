import { useEffect, useRef } from 'react';
import { matchesHotkey } from '@/lib/hotkeys';

/** 对话框与输入框里的 ⌘/Ctrl + Enter 留给它们自己。 */
function isIgnoredTarget(target: EventTarget | null): boolean {
  return (
    target instanceof Element && target.closest('[role="dialog"], input, textarea, select') !== null
  );
}

/**
 * ⌘/Ctrl + Enter 运行当前 SQL。在捕获阶段拦截并停止传播：
 * CodeMirror 的默认键位会把这个组合键当成「插入空行」，不能让它先拿到按键。
 */
export function useRunShortcut(onRun: () => void): void {
  const handlerRef = useRef(onRun);

  useEffect(() => {
    handlerRef.current = onRun;
  }, [onRun]);

  useEffect(() => {
    const listener = (event: KeyboardEvent): void => {
      if (!matchesHotkey(event, { key: 'Enter', mod: true }) || isIgnoredTarget(event.target)) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      handlerRef.current();
    };
    window.addEventListener('keydown', listener, { capture: true });
    return () => {
      window.removeEventListener('keydown', listener, { capture: true });
    };
  }, []);
}
