import { useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { useIdentityStore } from './state/identity';

/**
 * 身份切换后让所有查询失效：resetQueries 会取消在途请求、清空缓存（含未激活的查询）
 * 并按新身份重新拉取，所以界面上不会残留上一身份的数据。
 */
export function IdentitySync() {
  const queryClient = useQueryClient();

  useEffect(
    () =>
      useIdentityStore.subscribe((state, previous) => {
        if (state.userId !== previous.userId) {
          void queryClient.resetQueries();
        }
      }),
    [queryClient],
  );

  return null;
}
