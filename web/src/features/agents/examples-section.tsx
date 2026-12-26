import { useFieldArray, useFormContext, useFormState } from 'react-hook-form';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { AgentDefinition } from '@/lib/api';
import { messagesOf } from '@/lib/form-errors';
import { Field, ItemBox, Section, TextArea } from './fields';

/** 示例 SQL：问题与对应的只读 SQL。 */
export function ExamplesSection() {
  const { control, register } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  const { fields, append, remove } = useFieldArray({ control, name: 'example_sql' });
  const itemErrors = errors.example_sql;

  return (
    <Section
      title="示例 SQL"
      description="问题与对应的只读 SQL；示例帮 agent 学会口径。"
      action={
        <Button size="sm" variant="secondary" onClick={() => append({ question: '', sql: '' })}>
          添加示例
        </Button>
      }
    >
      {fields.length === 0 && <p className="text-xs text-muted-foreground">还没有示例 SQL。</p>}
      {fields.map((item, index) => (
        <ItemBox
          key={item.id}
          title={`示例 ${index + 1}`}
          removeLabel={`删除示例 ${index + 1}`}
          onRemove={() => remove(index)}
        >
          {messagesOf(itemErrors?.[index]).map((message) => (
            <p key={message} role="alert" className="text-xs text-destructive">
              {message}
            </p>
          ))}
          <Field
            label="问题"
            name={`example-${index}-question`}
            errors={messagesOf(itemErrors?.[index]?.question)}
          >
            {(field) => (
              <Input
                {...field}
                aria-label={`示例 ${index + 1} 的问题`}
                {...register(`example_sql.${index}.question`)}
              />
            )}
          </Field>
          <Field
            label="SQL"
            name={`example-${index}-sql`}
            hint="单条只读查询，只能引用这个 agent 的表。"
            errors={messagesOf(itemErrors?.[index]?.sql)}
          >
            {(field) => (
              <TextArea
                {...field}
                aria-label={`示例 ${index + 1} 的 SQL`}
                className="font-mono text-xs"
                rows={4}
                {...register(`example_sql.${index}.sql`)}
              />
            )}
          </Field>
        </ItemBox>
      ))}
    </Section>
  );
}
