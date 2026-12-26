import { Trash2 } from 'lucide-react';
import { useFieldArray, useFormContext, useFormState, useWatch } from 'react-hook-form';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { AgentDefinition, KnowledgeStore } from '@/lib/api';
import { messagesUnder } from '@/lib/form-errors';
import { removeAt } from './definition';
import { Section, TextArea } from './fields';

type Entries = [string, string][];

interface RecordEditorProps {
  title: string;
  /** 条目的叫法：业务词、指标。 */
  singular: string;
  keyLabel: string;
  valueLabel: string;
  addLabel: string;
  entries: Entries;
  valueMono?: boolean;
  errors: readonly string[];
  onChange: (entries: Entries) => void;
}

/** 词条 → 文本 的字典：业务词、指标定义。 */
function RecordEditor({
  title,
  singular,
  keyLabel,
  valueLabel,
  addLabel,
  entries,
  valueMono,
  errors,
  onChange,
}: RecordEditorProps) {
  const keyName = (index: number): string =>
    keyLabel === singular ? `${singular} ${index + 1}` : `${singular} ${index + 1} 的${keyLabel}`;
  const edit = (index: number, patch: Partial<[string, string]>): void => {
    onChange(
      entries.map((entry, position) =>
        position === index ? [patch[0] ?? entry[0], patch[1] ?? entry[1]] : entry,
      ),
    );
  };
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="flex items-center gap-2">
        <h3 className="text-xs font-medium text-foreground">{title}</h3>
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto"
          onClick={() => onChange([...entries, ['', '']])}
        >
          {addLabel}
        </Button>
      </div>
      {entries.length === 0 && <p className="text-xs text-muted-foreground">还没有{title}。</p>}
      {entries.map(([key, value], index) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: 行按位置标识：删掉一行后，其余行保持各自的内容。
          key={`${singular}-${index}`}
          className="grid items-center gap-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_auto]"
        >
          <Input
            aria-label={keyName(index)}
            placeholder={keyLabel}
            value={key}
            onChange={(event) => edit(index, [event.target.value, value])}
          />
          <Input
            aria-label={`${singular} ${index + 1} 的${valueLabel}`}
            placeholder={valueLabel}
            className={valueMono ? 'font-mono' : undefined}
            value={value}
            onChange={(event) => edit(index, [key, event.target.value])}
          />
          <Button
            variant="ghost"
            size="icon"
            aria-label={`删除${singular} ${index + 1}`}
            onClick={() => onChange(removeAt(entries, index))}
          >
            <Trash2 />
          </Button>
        </div>
      ))}
      {errors.length > 0 && (
        <p role="alert" className="text-xs text-destructive">
          {errors.join('；')}
        </p>
      )}
    </div>
  );
}

interface ValuesEditorProps {
  entries: [string, string[]][];
  errors: readonly string[];
  onChange: (entries: [string, string[]][]) => void;
}

/** 取值字典：列 → 取值列表；每行一个取值，行尾的空行不算取值。 */
function ValuesEditor({ entries, errors, onChange }: ValuesEditorProps) {
  const edit = (index: number, patch: Partial<[string, string[]]>): void => {
    onChange(
      entries.map((entry, position) =>
        position === index ? [patch[0] ?? entry[0], patch[1] ?? entry[1]] : entry,
      ),
    );
  };
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="flex items-center gap-2">
        <h3 className="text-xs font-medium text-foreground">取值字典</h3>
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto"
          onClick={() => onChange([...entries, ['', []]])}
        >
          添加取值字典
        </Button>
      </div>
      {entries.length === 0 && <p className="text-xs text-muted-foreground">还没有取值字典。</p>}
      {entries.map(([column, values], index) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: 行按位置标识：删掉一行后，其余行保持各自的内容。
          key={`values-${index}`}
          className="grid items-start gap-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_auto]"
        >
          <Input
            aria-label={`取值字典 ${index + 1} 的列`}
            placeholder="列，例如 sales.customers.region"
            className="font-mono"
            value={column}
            onChange={(event) => edit(index, [event.target.value, values])}
          />
          <TextArea
            aria-label={`取值字典 ${index + 1} 的取值`}
            placeholder="每行一个取值"
            rows={2}
            className="min-h-0 font-mono text-xs"
            value={values.join('\n')}
            onChange={(event) => edit(index, [column, event.target.value.split('\n')])}
          />
          <Button
            variant="ghost"
            size="icon"
            aria-label={`删除取值字典 ${index + 1}`}
            onClick={() => onChange(removeAt(entries, index))}
          >
            <Trash2 />
          </Button>
        </div>
      ))}
      {errors.length > 0 && (
        <p role="alert" className="text-xs text-destructive">
          {errors.join('；')}
        </p>
      )}
    </div>
  );
}

/** 知识库：业务词、表间关系、指标定义与取值字典。 */
export function KnowledgeSection() {
  const { control, register, setValue } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  const store = useWatch({ control, name: 'knowledge_store' });
  const {
    fields: joins,
    append,
    remove,
  } = useFieldArray({ control, name: 'knowledge_store.joins' });
  // 字典类编辑器的行数不定：整体替换知识库的这一部分。
  const setStore = (patch: Partial<KnowledgeStore>): void => {
    setValue('knowledge_store', { ...store, ...patch });
  };
  const storeErrors = errors.knowledge_store;

  return (
    <Section
      title="知识库"
      description="业务词、表间关系、指标定义与取值字典会作为上下文提供给 agent。"
    >
      <RecordEditor
        title="业务词"
        singular="业务词"
        keyLabel="业务词"
        valueLabel="含义"
        addLabel="添加业务词"
        entries={Object.entries(store.synonyms)}
        valueMono
        errors={messagesUnder(storeErrors?.synonyms)}
        onChange={(entries) => setStore({ synonyms: Object.fromEntries(entries) })}
      />

      <div className="flex min-w-0 flex-col gap-2">
        <div className="flex items-center gap-2">
          <h3 className="text-xs font-medium text-foreground">表间关系</h3>
          <Button
            variant="ghost"
            size="sm"
            className="ml-auto"
            onClick={() => append({ left: '', right: '' })}
          >
            添加关联
          </Button>
        </div>
        {joins.length === 0 && <p className="text-xs text-muted-foreground">还没有表间关系。</p>}
        {joins.map((join, index) => (
          <div
            key={join.id}
            className="grid items-center gap-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]"
          >
            <Input
              aria-label={`关联 ${index + 1} 的左侧`}
              placeholder="表.列"
              className="font-mono"
              {...register(`knowledge_store.joins.${index}.left`)}
            />
            <Input
              aria-label={`关联 ${index + 1} 的右侧`}
              placeholder="表.列"
              className="font-mono"
              {...register(`knowledge_store.joins.${index}.right`)}
            />
            <Button
              variant="ghost"
              size="icon"
              aria-label={`删除关联 ${index + 1}`}
              onClick={() => remove(index)}
            >
              <Trash2 />
            </Button>
          </div>
        ))}
        {messagesUnder(storeErrors?.joins).length > 0 && (
          <p role="alert" className="text-xs text-destructive">
            {messagesUnder(storeErrors?.joins).join('；')}
          </p>
        )}
      </div>

      <RecordEditor
        title="指标定义"
        singular="指标"
        keyLabel="名称"
        valueLabel="表达式"
        addLabel="添加指标"
        entries={Object.entries(store.sql_expressions)}
        valueMono
        errors={messagesUnder(storeErrors?.sql_expressions)}
        onChange={(entries) => setStore({ sql_expressions: Object.fromEntries(entries) })}
      />

      <ValuesEditor
        entries={Object.entries(store.column_values)}
        errors={messagesUnder(storeErrors?.column_values)}
        onChange={(entries) => setStore({ column_values: Object.fromEntries(entries) })}
      />
    </Section>
  );
}
