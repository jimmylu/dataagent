import { describe, expect, it } from 'vitest';
import { formatDateTime, formatNumber } from '../format';

describe('formatNumber', () => {
  it('千分位分隔', () => {
    expect(formatNumber(128_430)).toBe('128,430');
    expect(formatNumber(0)).toBe('0');
    expect(formatNumber(999)).toBe('999');
  });
});

describe('formatDateTime', () => {
  it('输出 YYYY-MM-DD HH:mm', () => {
    const date = new Date(2026, 11, 20, 9, 5);
    expect(formatDateTime(date.toISOString())).toBe('2026-12-20 09:05');
  });

  it('无法解析时原样返回', () => {
    expect(formatDateTime('not-a-date')).toBe('not-a-date');
  });
});
