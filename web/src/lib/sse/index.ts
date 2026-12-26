export type {
  SeqGap,
  SseErrorCode,
  SseEvent,
  SseEventName,
  SseEventPayloads,
  SseStream,
  SseStreamOptions,
} from './client';
export {
  DEFAULT_HEARTBEAT_TIMEOUT_MS,
  isSseEvent,
  openSseStream,
  SSE_EVENT_NAMES,
  SseError,
} from './client';
export { describeStreamError } from './stream-error';
