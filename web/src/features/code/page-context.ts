import { useRouterState } from '@tanstack/react-router';
import { useEffect } from 'react';
import { create } from 'zustand';
import { surfaceByPath } from '@/app/routes';
import type { CodePageContext } from '@/lib/api';

interface PageContextState {
  published: CodePageContext | null;
  publish: (context: CodePageContext | null) => void;
}

/** 页面登记给 Genie Code 的上下文；面板从任何页面都能读到当前页面的那一份。 */
const usePageContextStore = create<PageContextState>((set) => ({
  published: null,
  publish: (published) => set({ published }),
}));

/**
 * 页面把自己的上下文登记给 Genie Code：页面标题、当前选中的对象与页面上的资源摘要。
 * 登记的是内容而不是对象引用：同一份内容不会重复登记，页面卸载时撤下。
 */
export function usePageContext(context: CodePageContext): void {
  const publish = usePageContextStore((state) => state.publish);
  const key = JSON.stringify(context);

  useEffect(() => {
    publish(JSON.parse(key) as CodePageContext);
  }, [key, publish]);

  // 离开页面时撤下；同一页面内上下文变化时不经过空值。
  useEffect(
    () => () => {
      publish(null);
    },
    [publish],
  );
}

/**
 * 面板当前关联的页面：页面标识取自地址，标题、选中对象与摘要取自页面登记的内容。
 * 页面刚切换、登记还没跟上的那一刻，不会把上一个页面的内容算到新页面上。
 */
export function useCurrentCodeContext(): CodePageContext | null {
  const published = usePageContextStore((state) => state.published);
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const surface = surfaceByPath(pathname);
  if (!surface) {
    return null;
  }
  return { page: surface.id, ...(published?.page === surface.id ? published : {}) };
}
