import { openSseStream, type SseStream, type SseStreamOptions } from '@/lib/sse';
import { useIdentityStore } from './state/identity';

const API_BASE_URL = import.meta.env.VITE_API_BASE_URL ?? '/api/v1';

export type GenieStreamOptions = Omit<SseStreamOptions, 'getUserId'>;

/** 正在进行中的流。 */
const active = new Set<SseStream>();

// 切换身份：上一身份仍在进行的流全部中止，之后不再产出事件
// （服务端把连接断开当作停止请求）。
useIdentityStore.subscribe((state, previous) => {
  if (state.userId !== previous.userId) {
    for (const stream of [...active]) {
      stream.cancel();
    }
  }
});

/**
 * 打开一条 Genie 对话流：拼上 API 基路径，并带上当前身份。
 * 断线不自动续写，由调用方提示重试；切换身份时进行中的流会被中止。
 */
export function openGenieStream(path: string, options: GenieStreamOptions = {}): SseStream {
  const stream = openSseStream(`${API_BASE_URL}${path}`, {
    ...options,
    getUserId: () => useIdentityStore.getState().userId,
  });
  active.add(stream);
  const forget = (): void => {
    active.delete(stream);
  };
  const events = (async function* () {
    try {
      yield* stream.events;
    } finally {
      forget();
    }
  })();
  return {
    events,
    cancel: () => {
      forget();
      stream.cancel();
    },
    get lastSeq() {
      return stream.lastSeq;
    },
  };
}
