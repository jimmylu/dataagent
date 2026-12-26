import { createApi, createApiClient } from '@/lib/api';
import { useIdentityStore } from './state/identity';

/** 应用用的 API 客户端：身份取自身份 store，每次请求现读。 */
export const apiClient = createApiClient({
  getUserId: () => useIdentityStore.getState().userId,
});

export const api = createApi(apiClient);
