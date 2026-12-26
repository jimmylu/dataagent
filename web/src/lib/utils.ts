import { type ClassValue, clsx } from 'clsx';
import { twMerge } from 'tailwind-merge';

/** 合并类名：条件类名去假值，Tailwind 冲突类以后出现的为准。 */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
