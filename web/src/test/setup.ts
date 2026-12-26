import '@testing-library/jest-dom/vitest';
import { cleanup, configure } from '@testing-library/react';
import userEvent, { type UserEvent } from '@testing-library/user-event';
import { afterEach, beforeEach, expect, vi } from 'vitest';
import { useUiStore } from '@/app/state/ui';

// findBy* / waitFor 默认只等 1000ms，与 testTimeout 无关；挂载整个应用壳的首屏等待在机器忙时会被击穿。
configure({ asyncUtilTimeout: 3000 });

/**
 * 在途 user-event 调用登记表。
 *
 * user-event 没有取消在途按键链的 API：用例超时或被中断后，`user.type` 的按键链会继续按
 * 「派发那一刻的 document.activeElement」派发事件；如果它跨过用例边界，就可能把
 * keyup(' ')/keypress('Enter') 补发的 click 打到下一个用例刚聚焦的按钮上（例如「保存」）。
 * 这里给 `userEvent.setup()` 返回的每个 API 包一层，记录尚未落定的调用，并在 afterEach 里
 * 先等它们落定（此时旧 DOM 还在，遗留按键落在旧 DOM 上），再 cleanup；有残留就以明确信息失败。
 */
const inFlightUserEvents = new Set<Promise<unknown>>();
const USER_EVENT_DRAIN_TIMEOUT_MS = 5_000;

function isPromiseLike(value: unknown): value is PromiseLike<unknown> {
  return (
    (typeof value === 'object' || typeof value === 'function') &&
    value !== null &&
    'then' in value &&
    typeof (value as { then: unknown }).then === 'function'
  );
}

function trackUserEventApi(api: UserEvent): UserEvent {
  const tracked: Record<string, unknown> = {};
  for (const [name, member] of Object.entries(api as unknown as Record<string, unknown>)) {
    if (typeof member !== 'function') {
      tracked[name] = member;
      continue;
    }
    tracked[name] = (...args: unknown[]): unknown => {
      const result: unknown = (member as (...input: unknown[]) => unknown)(...args);
      if (name === 'setup' && typeof result === 'object' && result !== null) {
        return trackUserEventApi(result as UserEvent);
      }
      if (!isPromiseLike(result)) {
        return result;
      }
      const pending = Promise.resolve(result).finally(() => {
        inFlightUserEvents.delete(pending);
      });
      inFlightUserEvents.add(pending);
      return pending;
    };
  }
  return tracked as unknown as UserEvent;
}

const originalSetup = userEvent.setup;
Object.defineProperty(userEvent, 'setup', {
  configurable: true,
  writable: true,
  value: (options?: Parameters<typeof originalSetup>[0]): UserEvent =>
    trackUserEventApi(originalSetup(options)),
});

interface DrainResult {
  /** afterEach 开始时尚未落定的调用数（即残留数）。 */
  leaked: number;
  /** 排空等待结束后仍未落定的调用数。 */
  remaining: number;
  /** 实际等待的毫秒数。 */
  waitedMs: number;
}

async function drainInFlightUserEvents(): Promise<DrainResult> {
  const leaked = inFlightUserEvents.size;
  if (leaked === 0) {
    return { leaked: 0, remaining: 0, waitedMs: 0 };
  }
  const startedAt = Date.now();
  const deadline = startedAt + USER_EVENT_DRAIN_TIMEOUT_MS;
  while (inFlightUserEvents.size > 0) {
    const remainingMs = deadline - Date.now();
    if (remainingMs <= 0) {
      break;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<void>((resolve) => {
      timer = setTimeout(resolve, remainingMs);
    });
    try {
      await Promise.race([Promise.allSettled([...inFlightUserEvents]), timeout]);
    } finally {
      if (timer !== undefined) {
        clearTimeout(timer);
      }
    }
  }
  return { leaked, remaining: inFlightUserEvents.size, waitedMs: Date.now() - startedAt };
}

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

afterEach(async () => {
  // 先排空在途 user-event（旧 DOM 尚未卸载，遗留按键落在旧 DOM 上），再 cleanup。
  const drain = await drainInFlightUserEvents();
  cleanup();
  vi.unstubAllGlobals();
  if (drain.leaked > 0) {
    const testName = expect.getState().currentTestName ?? '当前用例';
    throw new Error(
      `user-event 调用未落定：用例「${testName}」结束时仍有 ${drain.leaked} 个在途调用` +
        `（已排空等待 ${drain.waitedMs}ms，剩余 ${drain.remaining} 个）。` +
        '请 await 所有 user.click / user.type 等调用，不要在用例结束前留下在途按键链。',
    );
  }
});
