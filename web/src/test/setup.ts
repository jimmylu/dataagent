import '@testing-library/jest-dom/vitest';
import { cleanup, configure } from '@testing-library/react';
import { afterEach, beforeEach, vi } from 'vitest';
import { useUiStore } from '@/app/state/ui';

// findBy* / waitFor 默认只等 1000ms，与 testTimeout 无关；挂载整个应用壳的首屏等待在机器忙时会被击穿。
configure({ asyncUtilTimeout: 3000 });

/**
 * jsdom 不实现 matchMedia；这里给一个可按宽度切换的默认实现。
 * 需要控制宽度的用例用 `src/test/match-media.ts` 的 installMatchMedia 覆盖。
 */
function defaultMatchMedia(query: string): MediaQueryList {
  return {
    matches: false,
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
    dispatchEvent: () => false,
  } as MediaQueryList;
}

beforeEach(() => {
  window.matchMedia = vi.fn(defaultMatchMedia);
  window.localStorage.clear();
  // 界面状态是模块级 store：每个用例都从“面板都关着”开始，不受上一个用例影响。
  useUiStore.setState({ sidebarCollapsed: false, codePanelOpen: false, commandOpen: false });
  // 路由切换时会调用 scrollTo，jsdom 未实现，这里静音。
  window.scrollTo = vi.fn();
  // cmdk 与 Radix 用到的两个浏览器 API，jsdom 都没有实现。
  Element.prototype.scrollIntoView = vi.fn();
  window.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  } as unknown as typeof ResizeObserver;
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
