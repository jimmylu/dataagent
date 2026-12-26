import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { DEFAULT_USER_ID } from '@/lib/identity';

interface IdentityState {
  userId: string;
  setUserId: (userId: string) => void;
}

/**
 * 当前身份（演示级）。请求头 X-User-Id 取自这里；
 * 切换后由 IdentitySync 让所有查询失效并重新拉取。
 */
export const useIdentityStore = create<IdentityState>()(
  persist(
    (set) => ({
      userId: DEFAULT_USER_ID,
      setUserId: (userId) => set({ userId }),
    }),
    { name: 'genie.identity' },
  ),
);
