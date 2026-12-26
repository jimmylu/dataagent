import { X } from 'lucide-react';
import { useState } from 'react';
import { AsyncBoundary } from '@/app/async-boundary';
import { getSurface } from '@/app/routes';
import { useUiStore } from '@/app/state/ui';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Composer } from '@/features/chat/composer';
import { ActionList } from './action-list';
import { useCurrentCodeContext } from './page-context';
import { CodeTurnView } from './turn-view';
import { useCodeTurns } from './use-code-turns';

/**
 * 右侧 Genie Code 面板：随当前页面关联，消息带页面上下文，
 * 动作以步骤显示；收起后不占位，也不影响主内容。
 */
export function CodePanel() {
  const open = useUiStore((state) => state.codePanelOpen);
  if (!open) {
    return null;
  }
  return <CodePanelContent />;
}

function CodePanelContent() {
  const setOpen = useUiStore((state) => state.setCodePanelOpen);
  const context = useCurrentCodeContext();
  const { turns, conversation, isRunning, send, stop, applyStep } = useCodeTurns();
  const [showActions, setShowActions] = useState(false);

  return (
    <aside
      aria-label="Genie Code 面板"
      className="flex w-96 shrink-0 flex-col border-l border-border bg-card"
    >
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-border px-3">
        <span className="text-sm font-medium">Genie Code</span>
        <Badge variant="outline">{context ? getSurface(context.page).label : '未关联页面'}</Badge>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <Button
            variant="ghost"
            size="sm"
            aria-pressed={showActions}
            onClick={() => setShowActions((value) => !value)}
          >
            动作清单
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label="关闭 Genie Code"
            onClick={() => setOpen(false)}
          >
            <X />
          </Button>
        </div>
      </div>

      {showActions && <ActionList page={context?.page ?? null} />}

      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        <AsyncBoundary
          query={conversation}
          isEmpty={() => turns.length === 0}
          loading={<LoadingState variant="text" rows={3} />}
          empty={
            <EmptyState
              title="还没有对话"
              description="描述你想在这个页面做什么，Genie Code 会通过页面的动作来完成。"
            />
          }
        >
          {() => (
            <div className="flex flex-col gap-5">
              {turns.map((turn) => (
                <CodeTurnView
                  key={turn.id}
                  turn={turn}
                  locked={isRunning}
                  onResolved={(step) => applyStep(turn.id, step)}
                />
              ))}
            </div>
          )}
        </AsyncBoundary>
      </div>

      <Composer
        label="Genie Code 消息"
        disabled={context === null}
        running={isRunning}
        placeholder={
          context === null
            ? '当前页面没有可关联的产品面'
            : '描述你想在这个页面做什么，Enter 发送，Shift+Enter 换行'
        }
        onSend={(text) => {
          if (context) {
            send(text, context);
          }
        }}
        onStop={() => void stop()}
      />
    </aside>
  );
}
