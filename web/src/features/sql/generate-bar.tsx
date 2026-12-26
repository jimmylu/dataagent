import { Sparkles } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { ErrorState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { GeneratedSql } from '@/lib/api';
import { fieldErrorText } from './field-errors';
import { useGenerateSql } from './queries';

export interface GenerateBarProps {
  /** 编辑器里现有的 SQL，作为生成时的参考。 */
  sql: string;
  onGenerated: (generated: GeneratedSql) => void;
}

/** 用自然语言生成或改写 SQL：生成后显示解释，并把 SQL 放进编辑器。 */
export function GenerateBar({ sql, onGenerated }: GenerateBarProps) {
  const generate = useGenerateSql();
  const [instruction, setInstruction] = useState('');
  const instructionError = fieldErrorText(generate.error, 'instruction');
  const failed = generate.isError && !instructionError;

  const submit = (event: FormEvent): void => {
    event.preventDefault();
    generate.mutate({ instruction, sql }, { onSuccess: onGenerated });
  };

  return (
    <form
      onSubmit={submit}
      aria-label="生成 SQL"
      className="flex shrink-0 flex-col gap-1.5 border-b border-border px-3 py-2"
    >
      <div className="flex items-center gap-2">
        <Sparkles aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
        <Input
          aria-label="用自然语言描述要生成的 SQL"
          placeholder="用一句话描述要查什么，例如：各地区的订单数"
          value={instruction}
          onChange={(event) => setInstruction(event.target.value)}
          aria-invalid={instructionError ? true : undefined}
          aria-describedby={instructionError ? 'generate-instruction-error' : undefined}
        />
        <Button type="submit" variant="secondary" disabled={generate.isPending}>
          {generate.isPending ? '生成中…' : '生成 SQL'}
        </Button>
      </div>
      {instructionError && (
        <p id="generate-instruction-error" className="text-xs text-destructive">
          {instructionError}
        </p>
      )}
      {generate.data && (
        <p className="text-xs text-muted-foreground">{`说明：${generate.data.explanation}`}</p>
      )}
      {failed && <ErrorState error={generate.error} title="生成失败" />}
    </form>
  );
}
