import { describe, expect, it } from 'vitest';
import { cn } from '../utils';

describe('cn', () => {
  it('合并类名并去重', () => {
    expect(cn('flex', 'items-center')).toBe('flex items-center');
  });

  it('条件为假的类名不出现', () => {
    expect(cn('flex', false && 'hidden', undefined, null, 'gap-2')).toBe('flex gap-2');
  });

  it('后出现的 Tailwind 冲突类覆盖先出现的', () => {
    expect(cn('px-2', 'px-4')).toBe('px-4');
    expect(cn('text-muted-foreground', 'text-foreground')).toBe('text-foreground');
  });
});
