import { renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { matchesHotkey, useHotkey } from '../hotkeys';

function keyEvent(init: Partial<KeyboardEvent>): KeyboardEvent {
  return new KeyboardEvent('keydown', { key: 'j', ...init });
}

describe('matchesHotkey', () => {
  it('mod 在 macOS 上是 ⌘，在其他平台上是 Ctrl', () => {
    expect(matchesHotkey(keyEvent({ metaKey: true }), { key: 'j', mod: true })).toBe(true);
    expect(matchesHotkey(keyEvent({ ctrlKey: true }), { key: 'j', mod: true })).toBe(true);
    expect(matchesHotkey(keyEvent({}), { key: 'j', mod: true })).toBe(false);
  });

  it('按键不分大小写，其余修饰键必须一致', () => {
    expect(matchesHotkey(keyEvent({ key: 'J', metaKey: true }), { key: 'j', mod: true })).toBe(
      true,
    );
    expect(matchesHotkey(keyEvent({ key: 'k', metaKey: true }), { key: 'j', mod: true })).toBe(
      false,
    );
    expect(
      matchesHotkey(keyEvent({ metaKey: true, shiftKey: true }), { key: 'j', mod: true }),
    ).toBe(false);
    expect(
      matchesHotkey(keyEvent({ metaKey: true, shiftKey: true }), {
        key: 'j',
        mod: true,
        shift: true,
      }),
    ).toBe(true);
  });
});

describe('useHotkey', () => {
  it('命中时调用处理函数并阻止默认行为，卸载后不再监听', () => {
    const handler = vi.fn();
    const { unmount } = renderHook(() => useHotkey({ key: 'j', mod: true }, handler));

    const event = new KeyboardEvent('keydown', { key: 'j', metaKey: true, cancelable: true });
    window.dispatchEvent(event);
    expect(handler).toHaveBeenCalledTimes(1);
    expect(event.defaultPrevented).toBe(true);

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'j', cancelable: true }));
    expect(handler).toHaveBeenCalledTimes(1);

    unmount();
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'j', metaKey: true, cancelable: true }),
    );
    expect(handler).toHaveBeenCalledTimes(1);
  });
});
