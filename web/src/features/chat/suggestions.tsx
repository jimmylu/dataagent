import { Button } from '@/components/ui/button';
import type { ChatEntry } from '@/lib/api';
import { useSuggestionsQuery } from './queries';

export interface SuggestionsProps {
  entry: ChatEntry;
  agentId: string | null;
  onPick: (question: string) => void;
}

/**
 * 新会话的推荐问题：来自所选入口的基准题与示例问题，点击后作为问题发送。
 * 加载中、失败或没有推荐问题时都不占位。
 */
export function Suggestions({ entry, agentId, onPick }: SuggestionsProps) {
  const query = useSuggestionsQuery(entry, agentId, true);
  const questions = query.data ?? [];

  if (questions.length === 0) {
    return null;
  }

  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs font-medium text-muted-foreground">推荐问题</h3>
      <ul aria-label="推荐问题" className="flex flex-col items-start gap-1">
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
    </div>
  );
}
