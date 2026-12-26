import { useFormContext, useFormState } from 'react-hook-form';
import { Input } from '@/components/ui/input';
import type { AgentDefinition } from '@/lib/api';
import { messagesOf } from '@/lib/form-errors';
import { Field, Section, TextArea } from './fields';

/** 基本信息：标识（创建后不可修改）、名称、描述与业务规则。 */
export function BasicsSection() {
  const { control, register } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  return (
    <Section title="基本信息" description="名称与描述必填；标识创建后不可修改。">
      <div className="grid gap-3 lg:grid-cols-2">
        <Field label="标识" name="agent-id" hint="创建后不可修改">
          {(field) => <Input {...field} {...register('id')} readOnly className="font-mono" />}
        </Field>
        <Field label="名称" name="agent-name" errors={messagesOf(errors.name)}>
          {(field) => <Input {...field} {...register('name')} />}
        </Field>
      </div>
      <Field label="描述" name="agent-description" errors={messagesOf(errors.description)}>
        {(field) => <TextArea {...field} {...register('description')} rows={2} />}
      </Field>
      <Field
        label="业务规则"
        name="agent-instructions"
        hint="口径与约束；每次问数都会作为上下文提供给 agent。"
        errors={messagesOf(errors.instructions)}
      >
        {(field) => <TextArea {...field} {...register('instructions')} rows={4} />}
      </Field>
    </Section>
  );
}
