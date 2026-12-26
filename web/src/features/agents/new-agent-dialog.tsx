import { zodResolver } from '@hookform/resolvers/zod';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { useForm } from 'react-hook-form';
import { z } from 'zod';
import { api } from '@/app/api';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import type { AgentDefinitionSummary } from '@/lib/api';
import { messagesOf } from '@/lib/form-errors';
import {
  AGENT_ID_MESSAGE,
  AGENT_ID_PATTERN,
  describeError,
  emptyDefinition,
  fieldErrorsOf,
} from './definition';
import { Field } from './fields';
import { agentKeys } from './queries';

/** 形状校验：标识的格式与名称必填；标识是否已被占用仍以已有定义为准。 */
const newAgentSchema = z.object({
  id: z.string().trim().regex(AGENT_ID_PATTERN, AGENT_ID_MESSAGE),
  name: z.string().trim().min(1, '名称不能为空'),
});
type NewAgentValues = z.infer<typeof newAgentSchema>;
const FIELDS = new Set<string>(['id', 'name']);

export interface NewAgentDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  definitions: readonly AgentDefinitionSummary[];
  /** 草稿写好后跳到这个 agent 的表单。 */
  onCreated: (agentId: string) => void;
}

/**
 * 新建 agent：填标识与名称。定义要到表单里保存后才落盘，
 * 这里先把这笔「未保存的修改」记成草稿，刷新页面也不会丢。
 */
export function NewAgentDialog({
  open,
  onOpenChange,
  definitions,
  onCreated,
}: NewAgentDialogProps) {
  const queryClient = useQueryClient();
  const form = useForm<NewAgentValues>({
    resolver: zodResolver(newAgentSchema),
    mode: 'onSubmit',
    defaultValues: { id: '', name: '' },
  });
  const {
    formState: { errors },
    handleSubmit,
    register,
    reset,
    setError,
  } = form;
  // 不对应任何字段的失败说明（例如没有权限）；表单一改就不再适用。
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => form.watch(() => setProblem(null)).unsubscribe, [form]);

  const create = useMutation({
    mutationFn: (values: NewAgentValues) =>
      api.agentDefinitions.putDraft(values.id, emptyDefinition(values.id, values.name)),
    onSuccess: (draft) => {
      queryClient.setQueryData(agentKeys.draft(draft.agent_id), draft);
      reset({ id: '', name: '' });
      setProblem(null);
      onOpenChange(false);
      onCreated(draft.agent_id);
    },
    onError: (error) => {
      // 字段级 422 映射回对应字段，其余的作为整体说明。
      let unmapped = 0;
      for (const item of fieldErrorsOf(error)) {
        const [field] = item.loc;
        if (item.loc.length === 1 && FIELDS.has(field as string)) {
          setError(field as keyof NewAgentValues, { type: item.type, message: item.message });
        } else {
          unmapped += 1;
        }
      }
      setProblem(unmapped > 0 ? describeError(error).message : null);
    },
  });

  const submit = handleSubmit((values) => {
    // 给已有 agent 写草稿会盖掉它的草稿，这里先拦下。
    if (definitions.some((item) => item.id === values.id)) {
      setError('id', { type: 'taken', message: `标识已被占用：${values.id}` });
      return;
    }
    setProblem(null);
    create.mutate(values);
  });

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>新建 Agent</DialogTitle>
          <DialogDescription>填写标识与名称；创建后在表单里继续配置并保存。</DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} className="flex flex-col gap-3">
          <Field
            label="标识"
            name="new-agent-id"
            hint="小写字母、数字、下划线与连字符；创建后不可修改。"
            errors={messagesOf(errors.id)}
          >
            {(control) => (
              <Input {...control} {...register('id')} autoFocus className="font-mono" />
            )}
          </Field>
          <Field label="名称" name="new-agent-name" errors={messagesOf(errors.name)}>
            {(control) => <Input {...control} {...register('name')} />}
          </Field>
          {problem && (
            <p role="alert" className="text-xs text-destructive">
              {problem}
            </p>
          )}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => onOpenChange(false)}>
              取消
            </Button>
            <Button type="submit" disabled={create.isPending}>
              创建
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
