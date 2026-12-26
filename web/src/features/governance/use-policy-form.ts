import { zodResolver } from '@hookform/resolvers/zod';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { type FieldPath, type UseFormReturn, useForm } from 'react-hook-form';
import { isApiError, type PolicyDocument } from '@/lib/api';
import { clonePolicy, orderedGroups, policyKey } from './draft';
import { fieldErrorsFrom, isDocumentError } from './field-errors';
import { policySchema } from './policy-schema';
import { useSavePolicy } from './queries';

/** 表单里的名字会拼进字段路径；这几个字符会让路径指向别的字段。 */
const UNSAFE_KEY = /[.[\]'"]/;
const UNSAFE_KEY_MESSAGE = '不能包含 . [ ] 或引号';

interface Base {
  /** 草稿所基于的服务端文档的内容指纹。 */
  synced: string;
  /** 草稿有未保存更改时，服务端文档又变了。 */
  conflict: boolean;
}

export interface PolicyFailure {
  title: string;
  detail: string;
  /** 落不到任何输入框上的错误说明。 */
  lines: string[];
}

export interface PolicyForm {
  form: UseFormReturn<PolicyDocument>;
  /** 页面上的那份文档。 */
  policy: PolicyDocument;
  /** 表单与服务端文档不同：需要保存或放弃。 */
  dirty: boolean;
  conflict: boolean;
  /** 最近一次保存的失败说明；表单一改就不再适用。 */
  failure: PolicyFailure | null;
  isSaving: boolean;
  /** 上一次保存成功，且之后没有再改。 */
  saved: boolean;
  /** 返回 null 表示已加入文档；返回字符串是拒绝的原因。 */
  addUser: (userId: string, groups: readonly string[]) => string | null;
  removeUser: (userId: string) => void;
  setUserGroups: (userId: string, groups: readonly string[]) => void;
  addGroup: (name: string) => string | null;
  removeGroup: (name: string) => void;
  addTable: (group: string, table: string) => string | null;
  removeTable: (group: string, table: string) => void;
  /** 放弃未保存的更改，回到服务端文档。 */
  reset: () => void;
  submit: () => void;
}

function describeSaveError(error: unknown, errorCount: number, lines: string[]): PolicyFailure {
  if (isApiError(error) && error.status === 422) {
    return {
      title:
        errorCount > 0 ? `保存被拒绝：${errorCount} 项校验未通过` : '保存被拒绝：策略未通过校验',
      detail: '策略未变更。修正标出的字段后再保存，文档仍保持未保存状态。',
      lines,
    };
  }
  if (isApiError(error) && error.status === 403) {
    return { title: '无权访问', detail: error.message, lines };
  }
  if (isApiError(error) && error.status === 404) {
    return { title: '未找到', detail: error.message, lines };
  }
  return {
    title: '保存失败',
    detail: error instanceof Error ? error.message : String(error),
    lines,
  };
}

/**
 * 策略表单：页面上的编辑都落在 React Hook Form 持有的这份文档里，保存时整份交给后端校验。
 *
 * - 保存前先过形状校验（Zod）；被服务端拒绝时，字段级 422 映射回对应字段；
 * - 表单一改，上一次保存的失败说明与字段错误就不再适用；
 * - 服务端文档变化时（保存、Genie Code 改动、重新拉取）：
 *   表单没有未保存更改就直接换成服务端的内容，否则保留表单并标记冲突，由用户决定是否载入最新策略。
 */
export function usePolicyForm(server: PolicyDocument | undefined): PolicyForm {
  const form = useForm<PolicyDocument>({
    resolver: zodResolver(policySchema),
    mode: 'onSubmit',
    defaultValues: { users: {}, groups: {} },
  });
  const {
    clearErrors,
    getValues,
    handleSubmit,
    reset: resetForm,
    setError,
    setValue,
    unregister,
  } = form;
  /** 上一次保存被拒时，服务端指出的字段；表单一改就不再适用。 */
  const serverPaths = useRef<string[]>([]);
  const save = useSavePolicy();
  const [base, setBase] = useState<Base | null>(null);
  const [failure, setFailure] = useState<PolicyFailure | null>(null);
  const serverKey = server ? policyKey(server) : null;
  const policy = form.watch();
  const dirty = base !== null && serverKey !== null && policyKey(policy) !== serverKey;

  // 服务端内容变了：干净就换成服务端的内容，有未保存更改就保留并标记冲突。
  useLayoutEffect(() => {
    if (!server || serverKey === null || base?.synced === serverKey) {
      return;
    }
    const currentKey = policyKey(getValues());
    const clean = base === null || currentKey === base.synced || currentKey === serverKey;
    if (clean) {
      resetForm(clonePolicy(server));
    }
    setBase({ synced: serverKey, conflict: !clean });
  }, [base, getValues, resetForm, server, serverKey]);

  // 表单一改，上一次保存的失败说明与它指出的字段错误就不再适用。
  useEffect(
    () =>
      form.watch(() => {
        if (serverPaths.current.length > 0) {
          serverPaths.current = [];
          clearErrors();
        }
        setFailure(null);
      }).unsubscribe,
    [clearErrors, form],
  );

  return {
    form,
    policy,
    dirty,
    // 草稿改回与服务端一致之后，就没有冲突要处理了。
    conflict: (base?.conflict ?? false) && dirty,
    failure,
    isSaving: save.isPending,
    saved: save.isSuccess && !dirty,

    addUser: (userId, groups) => {
      const name = userId.trim();
      if (!name) {
        return '请输入用户名';
      }
      if (UNSAFE_KEY.test(name)) {
        return `用户名${UNSAFE_KEY_MESSAGE}`;
      }
      if (getValues('users')[name]) {
        return `用户名已存在：${name}`;
      }
      setValue(`users.${name}`, { groups: orderedGroups(getValues(), groups) });
      return null;
    },
    removeUser: (userId) => {
      unregister(`users.${userId}`);
    },
    setUserGroups: (userId, groups) => {
      setValue(`users.${userId}.groups`, orderedGroups(getValues(), groups));
    },

    addGroup: (name) => {
      const group = name.trim();
      if (!group) {
        return '请输入组名';
      }
      if (UNSAFE_KEY.test(group)) {
        return `组名${UNSAFE_KEY_MESSAGE}`;
      }
      if (getValues('groups')[group]) {
        return `组已存在：${group}`;
      }
      // 只写新组自己的路径：整份替换 groups 会让每个组里的规则行重新挂载。
      setValue(`groups.${group}`, { tables: [], row_filters: [], column_masks: [] });
      return null;
    },
    removeGroup: (name) => {
      unregister(`groups.${name}`);
      // 组没了，成员也就不能再属于它：连带把每个用户从这个组里移出，
      // 保存时整份文档里不再有指向它的引用。
      for (const [userId, user] of Object.entries(getValues('users'))) {
        if (user.groups.includes(name)) {
          setValue(
            `users.${userId}.groups`,
            user.groups.filter((group) => group !== name),
          );
        }
      }
    },

    addTable: (group, table) => {
      const pattern = table.trim();
      if (!pattern) {
        return '请输入表名或通配模式';
      }
      const tables = getValues(`groups.${group}.tables`);
      if (tables.includes(pattern)) {
        return `表权限已存在：${pattern}`;
      }
      setValue(`groups.${group}.tables`, [...tables, pattern]);
      return null;
    },
    removeTable: (group, table) => {
      setValue(
        `groups.${group}.tables`,
        getValues(`groups.${group}.tables`).filter((item) => item !== table),
      );
    },

    reset: () => {
      if (!server) {
        return;
      }
      resetForm(clonePolicy(server));
      setBase({ synced: policyKey(server), conflict: false });
      setFailure(null);
    },
    submit: () => {
      setFailure(null);
      serverPaths.current = [];
      clearErrors();
      void handleSubmit((valid) => {
        save.mutate(clonePolicy(valid), {
          onSuccess: (envelope) => {
            const saved = envelope.policy;
            resetForm(clonePolicy(saved));
            setBase({ synced: policyKey(saved), conflict: false });
          },
          onError: (error) => {
            const details =
              isApiError(error) && error.status === 422 ? fieldErrorsFrom(error.details) : [];
            // 字段级 422 映射回对应字段；同一字段上的多条说明合并显示。
            const byPath = new Map<string, { type: string; messages: string[] }>();
            const lines: string[] = [];
            for (const item of details) {
              if (isDocumentError(item)) {
                lines.push(
                  item.loc.length > 0 ? `${item.loc.join('.')}：${item.message}` : item.message,
                );
                continue;
              }
              const path = item.loc.join('.');
              const existing = byPath.get(path);
              if (existing) {
                existing.messages.push(item.message);
              } else {
                byPath.set(path, { type: item.type, messages: [item.message] });
              }
            }
            setFailure(describeSaveError(error, details.length, lines));
            serverPaths.current = [...byPath.keys()];
            for (const [path, item] of byPath) {
              setError(path as FieldPath<PolicyDocument>, {
                type: item.type,
                message: item.messages.join('；'),
              });
            }
          },
        });
      })();
    },
  };
}
