import { zodResolver } from '@hookform/resolvers/zod';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { type FieldPath, type UseFormReturn, useForm } from 'react-hook-form';
import { api } from '@/app/api';
import { useAgentDefinitionsQuery } from '@/app/queries';
import type { AgentDefinition } from '@/lib/api';
import {
  emptyDefinition,
  fieldErrorsOf,
  normalizeDefinition,
  sameDefinition,
  toPayload,
} from './definition';
import { definitionSchema } from './definition-schema';
import { agentKeys, useDefinitionQuery, useDraftQuery } from './queries';

/** 正在编辑的内容来自哪里：草稿优先，其次已保存的定义，最后是新建的骨架。 */
export type DefinitionSource = 'draft' | 'saved' | 'new';

/** 停止输入多久后把表单写成草稿。 */
export const AUTOSAVE_DELAY_MS = 400;

export type DraftStatus = 'idle' | 'pending' | 'saving' | 'saved' | 'error';

interface EditorState {
  agentId: string;
  /** 上一次同步到的服务端内容；表单与它不同就说明有改动要写成草稿。 */
  applied: string;
  source: DefinitionSource;
  /** 自己刚写出去的草稿内容：它原样回来时不能覆盖表单里更新的输入。 */
  sent: string | null;
}

export interface ServerDefinition {
  source: DefinitionSource;
  definition: AgentDefinition;
}

export interface AgentEditor {
  agentId: string;
  /** 服务端正在编辑的那份内容；数据到位前为 null。 */
  server: ServerDefinition | null;
  /** React Hook Form 的表单实例：字段注册、数组、错误与提交都在这里。 */
  form: UseFormReturn<AgentDefinition>;
  /** 表单当前内容；数据到位前为 null。 */
  values: AgentDefinition | null;
  source: DefinitionSource | null;
  /** 已保存的定义是否存在（新建的 agent 还没有）。 */
  exists: boolean;
  accessible: boolean;
  /** 已保存的定义；新建的 agent 还没有。 */
  saved: AgentDefinition | null;
  /** 表单与已保存的定义不同（或还没保存过）。 */
  hasUnsaved: boolean;
  /** 表单里有还没写进草稿的修改。 */
  dirty: boolean;
  draftStatus: DraftStatus;
  draftError: unknown;
  /** 草稿最近一次写入的时间。 */
  draftUpdatedAt: string | null;
  isLoading: boolean;
  loadError: unknown;
  reload: () => void;
  /** 最近一次保存被服务端指出的字段位置数；错误本身已映射到表单字段上。 */
  saveFieldErrorCount: number;
  saveError: unknown;
  discardError: unknown;
  isSaving: boolean;
  isDiscarding: boolean;
  save: () => void;
  discard: () => void;
}

const INERT: Omit<AgentEditor, 'form'> = {
  agentId: '',
  server: null,
  values: null,
  source: null,
  exists: false,
  accessible: false,
  saved: null,
  hasUnsaved: false,
  dirty: false,
  draftStatus: 'idle',
  draftError: null,
  draftUpdatedAt: null,
  isLoading: false,
  loadError: null,
  reload: () => {},
  saveFieldErrorCount: 0,
  saveError: null,
  discardError: null,
  isSaving: false,
  isDiscarding: false,
  save: () => {},
  discard: () => {},
};

/**
 * 一个 agent 的编辑状态：表单内容、服务端内容与两者之间的同步。
 *
 * 表单由 React Hook Form 持有（形状校验用 Zod），服务端内容（草稿优先）是基线：
 * - 用户改动表单 → 防抖写成草稿 → 草稿回来后只更新基线，不打断输入；
 *   没等到防抖就离开页面（刷新、关闭、切换标签页）时立即写；
 * - 服务端内容被别人改了（Genie Code 写草稿、保存定义）→ 表单换成新的内容；
 * - 保存前先过形状校验；保存被服务端拒绝时，字段级 422 映射回对应字段；
 * - 保存成功后表单以保存结果为准，并清掉草稿。
 */
export function useAgentEditor(agentId: string | null): AgentEditor {
  const id = agentId ?? '';
  const queryClient = useQueryClient();
  const list = useAgentDefinitionsQuery();
  const summary = list.data?.find((item) => item.id === id);
  // 刚创建的 agent：列表还没刷新回来时也按“已存在”处理，避免表单闪回新建骨架。
  const [createdId, setCreatedId] = useState<string | null>(null);
  const exists = summary !== undefined || createdId === id;
  const definitionQuery = useDefinitionQuery(id, list.isSuccess && exists);
  const draftQuery = useDraftQuery(id, agentId !== null);

  const saved = useMemo(
    () => (definitionQuery.data ? normalizeDefinition(definitionQuery.data, id) : null),
    [definitionQuery.data, id],
  );
  const server = useMemo<ServerDefinition | null>(() => {
    if (!list.isSuccess || agentId === null) {
      return null;
    }
    if (draftQuery.data) {
      return { source: 'draft', definition: normalizeDefinition(draftQuery.data.definition, id) };
    }
    if (exists) {
      return saved ? { source: 'saved', definition: saved } : null;
    }
    return { source: 'new', definition: emptyDefinition(id) };
  }, [agentId, draftQuery.data, exists, id, list.isSuccess, saved]);
  const serverJson = server ? JSON.stringify(server.definition) : null;
  const serverSource = server?.source ?? null;

  const form = useForm<AgentDefinition>({
    resolver: zodResolver(definitionSchema),
    mode: 'onSubmit',
    defaultValues: emptyDefinition(''),
  });
  const { clearErrors, getValues, handleSubmit, reset, setError } = form;
  const [state, setState] = useState<EditorState | null>(null);
  const [saveError, setSaveError] = useState<unknown>(null);
  const [saveFieldErrorCount, setSaveFieldErrorCount] = useState(0);
  const current = state?.agentId === id ? state : null;
  const watched = form.watch();
  const formJson = JSON.stringify(watched);
  const dirty = current !== null && formJson !== current.applied;
  // 服务端指出的字段路径；表单一改，这些错误就不再适用。
  const serverPaths = useRef<string[]>([]);
  const clearServerErrors = (): void => {
    for (const path of serverPaths.current) {
      clearErrors(path as FieldPath<AgentDefinition>);
    }
    serverPaths.current = [];
    setSaveError(null);
    setSaveFieldErrorCount(0);
  };

  // 服务端内容变了：同步到表单。自己刚写出去的草稿原样回来时只更新基线。
  const stateRef = useRef(state);
  stateRef.current = state;
  useEffect(() => {
    if (serverJson === null || serverSource === null) {
      return;
    }
    const base = stateRef.current?.agentId === id ? stateRef.current : null;
    if (base?.applied === serverJson) {
      if (base.source !== serverSource) {
        setState({ ...base, source: serverSource });
      }
      return;
    }
    if (base?.sent === serverJson) {
      setState({ ...base, applied: serverJson, source: serverSource });
      return;
    }
    reset(JSON.parse(serverJson) as AgentDefinition);
    serverPaths.current = [];
    setSaveError(null);
    setSaveFieldErrorCount(0);
    setState({ agentId: id, applied: serverJson, source: serverSource, sent: null });
  }, [id, reset, serverJson, serverSource]);

  // 表单一改，上一次保存时服务端指出的字段错误就不再适用。
  useEffect(() => {
    const subscription = form.watch(() => {
      if (serverPaths.current.length > 0) {
        clearServerErrors();
      }
    });
    return () => subscription.unsubscribe();
  });

  const putDraft = useMutation({
    mutationFn: ({ definition, keepalive }: { definition: AgentDefinition; keepalive: boolean }) =>
      api.agentDefinitions.putDraft(id, definition, { keepalive }),
    onSuccess: (draft) => {
      queryClient.setQueryData(agentKeys.draft(id), draft);
    },
  });
  const save = useMutation({
    mutationFn: async ({
      definition,
      sending,
    }: {
      definition: AgentDefinition;
      sending: string;
    }) => {
      const result = exists
        ? await api.agentDefinitions.updateDefinition(id, definition)
        : await api.agentDefinitions.createDefinition(definition);
      // 草稿已经成了正式定义；REST 保存不像动作那样顺带清草稿。
      await api.agentDefinitions.deleteDraft(id).catch(() => undefined);
      return { result, sending };
    },
    onSuccess: ({ result, sending }) => {
      const normalized = normalizeDefinition(result, id);
      const savedJson = JSON.stringify(normalized);
      setCreatedId(id);
      // 保存期间又改了表单：保留这些改动，它们会作为新的草稿写回去。
      if (JSON.stringify(getValues()) === sending) {
        reset(normalized);
      }
      setState((previous) =>
        previous?.agentId === id
          ? { agentId: id, applied: savedJson, source: 'saved', sent: null }
          : previous,
      );
      queryClient.setQueryData(agentKeys.draft(id), null);
      serverPaths.current = [];
      setSaveError(null);
      setSaveFieldErrorCount(0);
      void queryClient.invalidateQueries({ queryKey: agentKeys.all });
    },
    onError: (error) => {
      // 字段级 422 映射回对应字段；同一字段上的多条说明合并显示。
      const byPath = new Map<string, { type: string; messages: string[] }>();
      for (const item of fieldErrorsOf(error)) {
        const path = item.loc.join('.');
        const existing = byPath.get(path);
        if (existing) {
          existing.messages.push(item.message);
        } else {
          byPath.set(path, { type: item.type, messages: [item.message] });
        }
      }
      setSaveError(error);
      setSaveFieldErrorCount(byPath.size);
      serverPaths.current = [...byPath.keys()].filter((path) => path.length > 0);
      for (const [path, item] of byPath) {
        if (path.length === 0) {
          continue;
        }
        setError(path as FieldPath<AgentDefinition>, {
          type: item.type,
          message: item.messages.join('；'),
        });
      }
    },
  });
  const discard = useMutation({
    mutationFn: () => api.agentDefinitions.deleteDraft(id),
    onSuccess: () => {
      queryClient.setQueryData(agentKeys.draft(id), null);
      clearServerErrors();
      void queryClient.invalidateQueries({ queryKey: agentKeys.draft(id) });
    },
  });

  // 防抖自动保存：表单与基线不同、且没有正在进行的保存或放弃。
  const latest = useRef<EditorState | null>(current);
  latest.current = current;
  const writeDraft = useRef(putDraft.mutate);
  writeDraft.current = putDraft.mutate;
  const busy = save.isPending || discard.isPending;
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => {
    if (!dirty || busy) {
      return;
    }
    const timer = setTimeout(() => {
      timerRef.current = null;
      const now = latest.current;
      if (!now || now.agentId !== id || formJson === now.applied) {
        return;
      }
      setState((previous) =>
        previous?.agentId === id ? { ...previous, sent: formJson } : previous,
      );
      writeDraft.current({ definition: JSON.parse(formJson) as AgentDefinition, keepalive: false });
    }, AUTOSAVE_DELAY_MS);
    timerRef.current = timer;
    return () => {
      clearTimeout(timer);
      if (timerRef.current === timer) {
        timerRef.current = null;
      }
    };
  }, [busy, dirty, formJson, id]);

  // 离开页面时，没等到防抖的输入立即写成草稿；请求带 keepalive，页面卸载后也发得出去。
  const flush = useRef<() => void>(() => {});
  flush.current = () => {
    const now = latest.current;
    const json = JSON.stringify(getValues());
    if (busy || !now || now.agentId !== id || json === now.applied) {
      return;
    }
    if (timerRef.current !== null) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    setState((previous) => (previous?.agentId === id ? { ...previous, sent: json } : previous));
    writeDraft.current({ definition: JSON.parse(json) as AgentDefinition, keepalive: true });
  };
  useEffect(() => {
    const run = (): void => flush.current();
    const onVisibilityChange = (): void => {
      if (document.visibilityState === 'hidden') {
        run();
      }
    };
    window.addEventListener('pagehide', run);
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      window.removeEventListener('pagehide', run);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, []);

  if (agentId === null) {
    return { ...INERT, form };
  }

  const values = current ? watched : null;
  const loadError = list.isError
    ? list.error
    : definitionQuery.isError
      ? definitionQuery.error
      : draftQuery.isError
        ? draftQuery.error
        : null;
  const draftStatus: DraftStatus = putDraft.isPending
    ? 'saving'
    : putDraft.isError
      ? 'error'
      : dirty
        ? 'pending'
        : current?.source === 'draft'
          ? 'saved'
          : 'idle';

  return {
    agentId: id,
    server,
    form,
    values,
    source: current?.source ?? null,
    exists,
    accessible: summary?.accessible ?? definitionQuery.data?.accessible ?? false,
    saved,
    hasUnsaved: values !== null && (saved === null || !sameDefinition(values, saved)),
    dirty,
    draftStatus,
    draftError: putDraft.error,
    draftUpdatedAt: draftQuery.data?.updated_at ?? null,
    isLoading: values === null && loadError === null,
    loadError,
    reload: () => {
      void list.refetch();
      void definitionQuery.refetch();
      void draftQuery.refetch();
    },
    saveFieldErrorCount,
    saveError,
    discardError: discard.error,
    isSaving: save.isPending,
    isDiscarding: discard.isPending,
    save: () => {
      clearServerErrors();
      void handleSubmit((valid) => {
        save.mutate({ definition: toPayload(valid), sending: JSON.stringify(getValues()) });
      })();
    },
    discard: () => discard.mutate(),
  };
}
