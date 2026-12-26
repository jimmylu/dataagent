import { useMutation } from '@tanstack/react-query';
import { api } from '@/app/api';
import { Button } from '@/components/ui/button';
import { type ChatTurn, isApiError } from '@/lib/api';

/** 这一轮里最近一次查询的 SQL：追问基于它与回答。 */
export function lastSql(turn: ChatTurn | undefined): string | null {
  for (let index = (turn?.events.length ?? 0) - 1; index >= 0; index -= 1) {
    const event = turn?.events[index];
    if (event?.type === 'sql_result' || event?.type === 'sql_call') {
      return event.sql;
    }
  }
  return null;
}

export interface FollowUpsProps {
  turn: ChatTurn;
  /** 点击一个追问：把它作为新的一轮发送。 */
  onPick: (question: string) => void;
}

/**
 * 一轮结束后的追问：按刚才的问题、SQL 与回答生成几个可以接着问的问题（`chat.suggest_followups`）。
 * 生成是一次模型调用，所以由用户点按钮触发；失败时说明原因，不显示追问。
 */
export function FollowUps({ turn, onPick }: FollowUpsProps) {
  const followups = useMutation({
    mutationFn: () =>
      api.chat.suggestFollowups({
        question: turn.question,
        sql: lastSql(turn),
        answer: turn.answer || null,
      }),
  });
  const questions = followups.data ?? [];

  return (
    <div className="flex flex-col items-start gap-1.5">
      <Button
        size="sm"
        variant="ghost"
        onClick={() => followups.mutate()}
        disabled={followups.isPending}
      >
        {followups.isPending ? '正在生成追问…' : '生成追问'}
      </Button>
      {followups.isError && (
        <p role="alert" className="text-xs text-destructive">
          {isApiError(followups.error) ? followups.error.message : '生成追问失败，请稍后重试。'}
        </p>
      )}
      {questions.length > 0 && (
        <ul aria-label="追问" className="flex flex-col items-start gap-1">
          {questions.map((question) => (
            <li key={question}>
              <Button
                variant="outline"
                size="sm"
                className="h-auto whitespace-normal text-left"
                onClick={() => onPick(question)}
              >
                {question}
              </Button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
