import { ApiError } from '../api/errors';
import { SseError } from './client';

/** 流中途出错时给用户看的话：接口拒绝按接口的说明，断线与其它错误给出可操作的说法。 */
export function describeStreamError(cause: unknown): string {
  if (cause instanceof ApiError) {
    return cause.message;
  }
  if (cause instanceof SseError) {
    return '连接中断，本轮没有完整结束，请重试。';
  }
  return cause instanceof Error ? cause.message : String(cause);
}
