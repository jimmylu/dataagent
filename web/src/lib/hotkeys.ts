import { useEffect } from 'react';

export interface HotkeyCombo {
  /** 按键，不分大小写。 */
  key: string;
  /** ⌘ 或 Ctrl。 */
  mod?: boolean;
  /** Shift；未指定时要求没有按下。 */
  shift?: boolean;
  /** Alt；未指定时要求没有按下。 */
  alt?: boolean;
}

export function matchesHotkey(event: KeyboardEvent, combo: HotkeyCombo): boolean {
  const mod = event.metaKey || event.ctrlKey;
  if (Boolean(combo.mod) !== mod) {
    return false;
  }
  if (event.shiftKey !== Boolean(combo.shift)) {
    return false;
  }
  if (event.altKey !== Boolean(combo.alt)) {
    return false;
  }
  return event.key.toLowerCase() === combo.key.toLowerCase();
}

/** 全局快捷键：挂在 window 的 keydown 上，命中时阻止默认行为。 */
export function useHotkey(combo: HotkeyCombo, handler: (event: KeyboardEvent) => void): void {
  const { key, mod, shift, alt } = combo;
  useEffect(() => {
    const listener = (event: KeyboardEvent): void => {
      if (matchesHotkey(event, { key, mod, shift, alt })) {
        event.preventDefault();
        handler(event);
      }
    };
    window.addEventListener('keydown', listener);
    return () => {
      window.removeEventListener('keydown', listener);
    };
  }, [key, mod, shift, alt, handler]);
}
