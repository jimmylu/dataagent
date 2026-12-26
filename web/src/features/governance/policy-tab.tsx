import { FormProvider } from 'react-hook-form';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { PolicyEnvelope } from '@/lib/api';
import { EffectPreview, type EffectPreviewValue } from './effect-preview';
import { GroupsPanel } from './groups-panel';
import { usePolicyForm } from './use-policy-form';
import { UsersPanel } from './users-panel';

export interface PolicyTabProps {
  envelope: PolicyEnvelope;
  preview: EffectPreviewValue | null;
  onPreview: (value: EffectPreviewValue) => void;
  selectedGroup: string | null;
  onSelectGroup: (name: string | null) => void;
}

/** 策略页签：用户与组的编辑、整份保存、校验错误与权限效果预览。 */
export function PolicyTab({
  envelope,
  preview,
  onPreview,
  selectedGroup,
  onSelectGroup,
}: PolicyTabProps) {
  const editor = usePolicyForm(envelope.policy);
  const { failure, policy } = editor;
  const groupNames = Object.keys(policy.groups);

  return (
    <FormProvider {...editor.form}>
      <div className="flex min-w-0 flex-col gap-4">
        <div className="flex flex-wrap items-center gap-2">
          {editor.dirty ? (
            <Badge variant="warning">未保存更改</Badge>
          ) : (
            <span className="text-xs text-muted-foreground">与服务端一致</span>
          )}
          {editor.saved && (
            <p role="status" className="text-xs text-success">
              已保存，策略已立即生效。
            </p>
          )}
          <div className="ml-auto flex items-center gap-2">
            <Button
              size="sm"
              variant="ghost"
              disabled={!editor.dirty || editor.isSaving}
              onClick={editor.reset}
            >
              放弃更改
            </Button>
            <Button size="sm" disabled={!editor.dirty || editor.isSaving} onClick={editor.submit}>
              {editor.isSaving ? '保存中…' : '保存策略'}
            </Button>
          </div>
        </div>

        {editor.conflict && (
          <div className="flex flex-wrap items-center gap-2 rounded-md border border-warning/40 bg-warning/5 px-3 py-2 text-xs">
            <span>
              服务端策略已变更（可能来自 Genie
              Code）。你的未保存更改仍保留在这里，保存会整份覆盖服务端的策略。
            </span>
            <Button size="sm" variant="secondary" onClick={editor.reset}>
              载入最新策略
            </Button>
          </div>
        )}

        {failure && (
          <div
            role="alert"
            className="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/5 px-3 py-2"
          >
            <p className="text-sm font-medium text-foreground">{failure.title}</p>
            <p className="text-xs text-muted-foreground">{failure.detail}</p>
            {failure.lines.map((line) => (
              <p key={line} className="text-xs text-destructive">
                {line}
              </p>
            ))}
          </div>
        )}

        <div className="grid min-w-0 gap-4 xl:grid-cols-[minmax(0,1fr)_24rem] xl:items-start">
          <div className="flex min-w-0 flex-col gap-6">
            <UsersPanel
              groups={groupNames}
              onAddUser={editor.addUser}
              onRemoveUser={editor.removeUser}
              onChangeGroups={editor.setUserGroups}
            />
            <GroupsPanel
              groupNames={groupNames}
              selected={selectedGroup}
              onSelect={onSelectGroup}
              onAddGroup={editor.addGroup}
              onRemoveGroup={editor.removeGroup}
              onAddTable={editor.addTable}
              onRemoveTable={editor.removeTable}
            />
          </div>
          <div className="xl:sticky xl:top-0">
            <EffectPreview
              users={Object.keys(envelope.policy.users)}
              preview={preview}
              onPreview={onPreview}
            />
          </div>
        </div>
      </div>
    </FormProvider>
  );
}
