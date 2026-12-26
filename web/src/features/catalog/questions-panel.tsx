import { useNavigate } from '@tanstack/react-router';
import { useState } from 'react';
import { useAgentsQuery } from '@/app/queries';
import { ErrorState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { selectClass } from '@/features/dashboards/controls';
import { cn } from '@/lib/utils';
import { useOpenInChat, useSuggestQuestions } from './queries';

export interface QuestionsPanelProps {
  table: string;
}

/** 推荐问题与去问数：选一个问题和回答者（默认 Genie One），新建问数会话并跳转过去。 */
export function QuestionsPanel({ table }: QuestionsPanelProps) {
  const navigate = useNavigate();
  const agents = useAgentsQuery();
  const suggest = useSuggestQuestions();
  const open = useOpenInChat();
  const [selected, setSelected] = useState<string | null>(null);
  const [chosen, setChosen] = useState('');

  const questions = suggest.data?.questions ?? [];
  const agentList = agents.data ?? [];
  const canAsk = agents.isSuccess && agentList.length > 0;
  // 换了身份后原先选的 agent 可能已不可访问：不在列表里就回到「自动」。
  const agentId = agentList.some((agent) => agent.id === chosen) ? chosen : '';
  const reason = agents.isError
    ? '无法获取 agent 列表，暂时不能打开问数。'
    : agents.isSuccess && agents.data.length === 0
      ? '当前身份没有可访问的 agent，无法打开问数。'
      : null;

  const ask = (): void => {
    if (!selected || !canAsk) {
      return;
    }
    open.mutate(
      { table, question: selected, agentId: agentId || null },
      {
        onSuccess: (opened) => {
          void navigate({
            to: '/chat',
            search: { session: opened.session.id, q: opened.question },
          });
        },
      },
    );
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle>推荐问题</CardTitle>
        <CardDescription>生成几个适合拿这张表去问数的问题。</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <div>
          <Button
            size="sm"
            variant="secondary"
            disabled={suggest.isPending}
            onClick={() => suggest.mutate(table)}
          >
            {suggest.isPending ? '生成中…' : '生成推荐问题'}
          </Button>
        </div>
        {suggest.isError && <ErrorState error={suggest.error} title="生成失败" />}
        {questions.length > 0 && (
          <div role="radiogroup" aria-label="推荐问题" className="flex flex-col gap-1">
            {questions.map((question) => (
              <label
                key={question}
                className={cn(
                  'flex cursor-pointer items-start gap-2 rounded-md border border-border px-3 py-2 transition-colors',
                  'hover:bg-accent',
                  selected === question && 'bg-accent',
                )}
              >
                <input
                  type="radio"
                  name={`question-${table}`}
                  className="mt-1 accent-foreground"
                  checked={selected === question}
                  onChange={() => setSelected(question)}
                />
                <span className="text-sm text-foreground">{question}</span>
              </label>
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <label htmlFor={`agent-${table}`} className="text-xs text-muted-foreground">
            由谁回答
          </label>
          <select
            id={`agent-${table}`}
            className={selectClass}
            value={agentId}
            disabled={!canAsk}
            onChange={(event) => setChosen(event.target.value)}
          >
            <option value="">自动（Genie One）</option>
            {agentList.map((agent) => (
              <option key={agent.id} value={agent.id}>
                {agent.name}
              </option>
            ))}
          </select>
          <Button size="sm" onClick={ask} disabled={!canAsk || !selected || open.isPending}>
            {open.isPending ? '正在打开…' : '去问数'}
          </Button>
          {reason && <span className="text-xs text-muted-foreground">{reason}</span>}
          {!reason && questions.length > 0 && !selected && (
            <span className="text-xs text-muted-foreground">先选择一个问题。</span>
          )}
        </div>
        {open.isError && <ErrorState error={open.error} title="打开问数失败" />}
      </CardContent>
    </Card>
  );
}
