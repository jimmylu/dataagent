import { useFieldArray, useFormContext, useFormState } from 'react-hook-form';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { AgentDefinition } from '@/lib/api';
import { messagesOf } from '@/lib/form-errors';
import { Field, ItemBox, Section, TextArea } from './fields';

/** 基准题：问题与可选的期望 SQL；评测用它衡量 agent 的准确率。 */
export function BenchmarksSection() {
  const { control, register } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  const { fields, append, remove } = useFieldArray({ control, name: 'benchmarks' });
  const itemErrors = errors.benchmarks;

  return (
    <Section
      title="基准题"
      description="问题与期望 SQL；评测时逐题比对结果。"
      action={
        <Button
          size="sm"
          variant="secondary"
          onClick={() => append({ question: '', expected_sql: null })}
        >
          添加基准题
        </Button>
      }
    >
      {fields.length === 0 && <p className="text-xs text-muted-foreground">还没有基准题。</p>}
      {fields.map((item, index) => (
        <ItemBox
          key={item.id}
          title={`基准题 ${index + 1}`}
          removeLabel={`删除基准题 ${index + 1}`}
          onRemove={() => remove(index)}
        >
          {messagesOf(itemErrors?.[index]).map((message) => (
            <p key={message} role="alert" className="text-xs text-destructive">
              {message}
            </p>
          ))}
          <Field
            label="问题"
            name={`benchmark-${index}-question`}
            errors={messagesOf(itemErrors?.[index]?.question)}
          >
            {(field) => (
              <Input
                {...field}
                aria-label={`基准题 ${index + 1} 的问题`}
                {...register(`benchmarks.${index}.question`)}
              />
            )}
          </Field>
          <Field
            label="期望 SQL"
            name={`benchmark-${index}-expected-sql`}
            hint="可留空；填写后评测会比对两条 SQL 的结果。"
            errors={messagesOf(itemErrors?.[index]?.expected_sql)}
          >
            {(field) => (
              <TextArea
                {...field}
                aria-label={`基准题 ${index + 1} 的期望 SQL`}
                className="font-mono text-xs"
                rows={4}
                {...register(`benchmarks.${index}.expected_sql`, {
                  setValueAs: (value: string) => (value === '' ? null : value),
                })}
              />
            )}
          </Field>
        </ItemBox>
      ))}
    </Section>
  );
}
