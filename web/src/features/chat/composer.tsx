import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';

export interface ComposerProps {
  /** 不可输入（例如没有选中会话、页面没有关联）。 */
  disabled: boolean;
  /** 本轮正在生成。 */
  running: boolean;
  onSend: (text: string) => void;
  onStop: () => void;
  /** 输入框的无障碍名称：问数用「提问」，Genie Code 用「Genie Code 消息」。 */
  label?: string;
  /** 占位文案；不给时按问数的场景给出。 */
  placeholder?: string;
  /** 预填进输入框的文字（例如从目录页带过来的问题）；变化时替换当前内容。 */
  initialText?: string;
}

/** 消息输入：多行，Enter 发送、Shift+Enter 换行；生成过程中禁用发送并给出停止入口。 */
export function Composer({
  disabled,
  running,
  onSend,
  onStop,
  label = '提问',
  placeholder,
  initialText,
}: ComposerProps) {
  const [text, setText] = useState(initialText ?? '');

  useEffect(() => {
    setText(initialText ?? '');
  }, [initialText]);

  const canSend = !disabled && !running && text.trim().length > 0;

  const submit = (): void => {
    if (!canSend) {
      return;
    }
    onSend(text);
    setText('');
  };

  return (
    <div className="flex shrink-0 flex-col gap-2 border-t border-border p-3">
      <textarea
        aria-label={label}
        rows={3}
        value={text}
        disabled={disabled || running}
        placeholder={
          placeholder ??
          (disabled
            ? '先新建或选择一个会话'
            : running
              ? '正在生成回答…'
              : '输入问题，Enter 发送，Shift+Enter 换行')
        }
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) {
            return;
          }
          event.preventDefault();
          submit();
        }}
        className={cn(
          'w-full resize-y rounded-md border border-input bg-transparent px-2.5 py-2 text-sm text-foreground transition-colors',
          'placeholder:text-muted-foreground',
          'outline-none focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring',
          'disabled:cursor-not-allowed disabled:opacity-50',
        )}
      />
      <div className="flex items-center justify-end gap-2">
        {running && (
          <Button variant="outline" onClick={onStop}>
            停止
          </Button>
        )}
        <Button onClick={submit} disabled={!canSend}>
          发送
        </Button>
      </div>
    </div>
  );
}
