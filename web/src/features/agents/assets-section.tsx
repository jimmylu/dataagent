import { Trash2 } from 'lucide-react';
import { useController, useFieldArray, useFormContext, useFormState } from 'react-hook-form';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { AgentDefinition } from '@/lib/api';
import { messagesOf, messagesUnder } from '@/lib/form-errors';
import { Field, ItemBox, Section, TextArea } from './fields';

type RequiredPath = `trusted_assets.${number}.parameters.${number}.required`;

interface ParameterRowProps {
  assetIndex: number;
  position: number;
  onRemove: () => void;
}

/** 可信资产的一个参数：名称、类型与是否必填。 */
function ParameterRow({ assetIndex, position, onRemove }: ParameterRowProps) {
  const { control, register } = useFormContext<AgentDefinition>();
  const { field } = useController<AgentDefinition, RequiredPath>({
    control,
    name: `trusted_assets.${assetIndex}.parameters.${position}.required`,
  });
  const label = `可信资产 ${assetIndex + 1} 的参数 ${position + 1}`;
  return (
    <div className="grid items-center gap-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto_auto]">
      <Input
        aria-label={`${label} 的名称`}
        placeholder="参数名"
        className="font-mono"
        {...register(`trusted_assets.${assetIndex}.parameters.${position}.name`)}
      />
      <Input
        aria-label={`${label} 的类型`}
        placeholder="类型，例如 integer"
        className="font-mono"
        {...register(`trusted_assets.${assetIndex}.parameters.${position}.type`)}
      />
      <label className="flex items-center gap-1 text-xs text-muted-foreground">
        <input
          type="checkbox"
          className="accent-foreground"
          aria-label={`${label} 是否必填`}
          checked={field.value}
          onChange={(event) => field.onChange(event.target.checked)}
        />
        必填
      </label>
      <Button variant="ghost" size="icon" aria-label={`删除${label}`} onClick={onRemove}>
        <Trash2 />
      </Button>
    </div>
  );
}

interface AssetParametersProps {
  index: number;
}

/** 一个可信资产的参数列表；参数声明要与 SQL 里的占位符一致。 */
function AssetParameters({ index }: AssetParametersProps) {
  const { control } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  const { fields, append, remove } = useFieldArray({
    control,
    name: `trusted_assets.${index}.parameters`,
  });
  const issues = messagesUnder(errors.trusted_assets?.[index]?.parameters);

  return (
    <fieldset className="flex min-w-0 flex-col gap-2 rounded-sm border border-border p-2">
      <legend className="px-1 text-xs font-medium text-muted-foreground">
        可信资产 {index + 1} 的参数
      </legend>
      {fields.length === 0 && (
        <p className="text-xs text-muted-foreground">没有参数；SQL 里也不要出现占位符。</p>
      )}
      {fields.map((parameter, position) => (
        <ParameterRow
          key={parameter.id}
          assetIndex={index}
          position={position}
          onRemove={() => remove(position)}
        />
      ))}
      {issues.length > 0 && (
        <p role="alert" className="text-xs text-destructive">
          {issues.join('；')}
        </p>
      )}
      <Button
        variant="ghost"
        size="sm"
        className="self-start"
        aria-label={`为可信资产 ${index + 1} 添加参数`}
        onClick={() => append({ name: '', type: '', required: true })}
      >
        添加参数
      </Button>
    </fieldset>
  );
}

/** 可信资产：名称、说明、参数与带占位符的 SQL。 */
export function AssetsSection() {
  const { control, register } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  const { fields, append, remove } = useFieldArray({ control, name: 'trusted_assets' });
  const itemErrors = errors.trusted_assets;

  return (
    <Section
      title="可信资产"
      description="经过审核、参数化的查询；问数时可以直接调用。"
      action={
        <Button
          size="sm"
          variant="secondary"
          onClick={() => append({ name: '', description: '', parameters: [], sql: '' })}
        >
          添加可信资产
        </Button>
      }
    >
      {fields.length === 0 && <p className="text-xs text-muted-foreground">还没有可信资产。</p>}
      {fields.map((asset, index) => (
        <ItemBox
          key={asset.id}
          title={`可信资产 ${index + 1}`}
          removeLabel={`删除可信资产 ${index + 1}`}
          onRemove={() => remove(index)}
        >
          {messagesOf(itemErrors?.[index]).map((message) => (
            <p key={message} role="alert" className="text-xs text-destructive">
              {message}
            </p>
          ))}
          <div className="grid gap-2 lg:grid-cols-2">
            <Field
              label="名称"
              name={`asset-${index}-name`}
              errors={messagesOf(itemErrors?.[index]?.name)}
            >
              {(field) => (
                <Input
                  {...field}
                  aria-label={`可信资产 ${index + 1} 的名称`}
                  className="font-mono"
                  {...register(`trusted_assets.${index}.name`)}
                />
              )}
            </Field>
            <Field
              label="说明"
              name={`asset-${index}-description`}
              errors={messagesOf(itemErrors?.[index]?.description)}
            >
              {(field) => (
                <Input
                  {...field}
                  aria-label={`可信资产 ${index + 1} 的说明`}
                  {...register(`trusted_assets.${index}.description`)}
                />
              )}
            </Field>
          </div>

          <AssetParameters index={index} />

          <Field
            label="SQL"
            name={`asset-${index}-sql`}
            hint="参数在 SQL 里写作 :参数名；声明的参数要与占位符一致。"
            errors={messagesOf(itemErrors?.[index]?.sql)}
          >
            {(field) => (
              <TextArea
                {...field}
                aria-label={`可信资产 ${index + 1} 的 SQL`}
                className="font-mono text-xs"
                rows={4}
                {...register(`trusted_assets.${index}.sql`)}
              />
            )}
          </Field>
        </ItemBox>
      ))}
    </Section>
  );
}
