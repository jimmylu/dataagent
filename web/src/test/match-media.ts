import { act } from '@testing-library/react';
import { vi } from 'vitest';

type Listener = (event: MediaQueryListEvent) => void;

export interface MatchMediaController {
  /** 改变视口宽度并通知所有订阅者（已包在 act 里）。 */
  setWidth: (width: number) => void;
  restore: () => void;
}

/**
 * jsdom 没有布局引擎，这里用一个按宽度求值的 matchMedia 替身：
 * 只识别 `(max-width: Npx)` 形式的查询。
 */
export function installMatchMedia(width: number): MatchMediaController {
  const original = window.matchMedia;
  let currentWidth = width;
  const listeners = new Map<string, Set<Listener>>();

  const evaluate = (query: string): boolean => {
    const match = /\(\s*max-width:\s*(\d+)px\s*\)/.exec(query);
    return match ? currentWidth <= Number(match[1]) : false;
  };

  const notify = (): void => {
    for (const [query, set] of listeners) {
      const event = { matches: evaluate(query), media: query } as MediaQueryListEvent;
      for (const listener of set) {
        listener(event);
      }
    }
  };

  window.matchMedia = vi.fn((query: string): MediaQueryList => {
    const set = listeners.get(query) ?? new Set<Listener>();
    listeners.set(query, set);
    return {
      media: query,
      get matches() {
        return evaluate(query);
      },
      onchange: null,
      addEventListener: (_type: string, listener: Listener) => {
        set.add(listener);
      },
      removeEventListener: (_type: string, listener: Listener) => {
        set.delete(listener);
      },
      addListener: (listener: Listener) => {
        set.add(listener);
      },
      removeListener: (listener: Listener) => {
        set.delete(listener);
      },
      dispatchEvent: () => false,
    } as MediaQueryList;
  }) as unknown as typeof window.matchMedia;

  return {
    setWidth: (next: number) => {
      currentWidth = next;
      act(() => {
        notify();
      });
    },
    restore: () => {
      window.matchMedia = original;
    },
  };
}
