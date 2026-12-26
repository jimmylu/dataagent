import { useNavigate } from '@tanstack/react-router';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '@/app/api';
import { useQueriesQuery } from '@/app/queries';
import type { SavedQuery } from '@/lib/api';
import { takeSqlHandoff } from './handoff';
import { useDraftQuery } from './queries';

/** 停止输入多久后把编辑器内容存成草稿。 */
const DRAFT_DEBOUNCE_MS = 600;

export type DraftStatus = 'idle' | 'saving' | 'saved' | 'error';

export interface SqlWorkspace {
  /** 编辑器内容；初始内容就绪之前编辑器不渲染。 */
  sql: string;
  ready: boolean;
  setSql: (sql: string) => void;
  saved: ReturnType<typeof useQueriesQuery>;
  selected: SavedQuery | null;
  /** 地址里的查询在列表里找不到。 */
  missing: boolean;
  /** 选中的查询有未保存的修改。 */
  dirty: boolean;
  open: (id: string) => void;
  clearSelection: () => void;
  draftStatus: DraftStatus;
}

function selectionKey(query: SavedQuery): string {
  return `${query.id} ${query.updated_at}`;
}

/**
 * SQL 工作区的编辑状态：编辑器里是什么、当前选中哪个已保存的查询、草稿存到哪一步。
 *
 * 初始内容按「目录页的交接 → 地址里选中的查询 → 草稿 → 空」的顺序取一次；
 * 之后只有选中项变了、或服务端的内容变了，编辑器才换成查询的内容。
 * 编辑器内容停下来后防抖存成草稿；没等到防抖就离开页面（刷新、关闭、切换标签页）时立即存。
 */
export function useSqlWorkspace(selectedId: string | undefined): SqlWorkspace {
  const navigate = useNavigate();
  const saved = useQueriesQuery();
  const draft = useDraftQuery();
  const [sql, setSql] = useState('');
  const [ready, setReady] = useState(false);
  const [draftStatus, setDraftStatus] = useState<DraftStatus>('idle');

  const selected = saved.data?.find((item) => item.id === selectedId) ?? null;
  const missing = selectedId !== undefined && saved.isSuccess && selected === null;
  const dirty = selected !== null && sql !== selected.sql;

  // 已经落到草稿里的内容：编辑器与它不同才需要再存。
  const storedRef = useRef('');
  const initializedRef = useRef(false);
  const appliedRef = useRef<string | null>(null);
  const draftTicketRef = useRef(0);

  // 目录页交接过来的查询：取走一次，之后就是普通的编辑内容。
  useEffect(() => {
    if (initializedRef.current) {
      return;
    }
    const handoff = takeSqlHandoff();
    if (handoff) {
      initializedRef.current = true;
      storedRef.current = '';
      setSql(handoff.sql);
      setReady(true);
    }
  }, []);

  // 初始内容：地址里选中的查询优先，其次是草稿。
  useEffect(() => {
    if (initializedRef.current || !saved.isFetched || !draft.isFetched) {
      return;
    }
    initializedRef.current = true;
    const initial = selected?.sql ?? draft.data?.sql ?? '';
    appliedRef.current = selected ? selectionKey(selected) : null;
    storedRef.current = initial;
    setSql(initial);
    setReady(true);
  }, [saved.isFetched, draft.isFetched, selected, draft.data]);

  // 选中项变了，或者服务端的内容变了：编辑器换成它的内容。
  useEffect(() => {
    if (!initializedRef.current || !selected) {
      return;
    }
    const key = selectionKey(selected);
    if (appliedRef.current === key) {
      return;
    }
    appliedRef.current = key;
    storedRef.current = selected.sql;
    setSql(selected.sql);
  }, [selected]);

  const saveDraft = useCallback((content: string, keepalive: boolean): void => {
    draftTicketRef.current += 1;
    const ticket = draftTicketRef.current;
    storedRef.current = content;
    setDraftStatus('saving');
    void api.queries.putDraft(content, { keepalive }).then(
      () => {
        if (ticket === draftTicketRef.current) {
          setDraftStatus('saved');
        }
      },
      () => {
        if (ticket === draftTicketRef.current) {
          setDraftStatus('error');
        }
      },
    );
  }, []);

  // 草稿：停止输入后防抖保存。
  const sqlRef = useRef(sql);
  sqlRef.current = sql;
  const timerRef = useRef<number | null>(null);
  useEffect(() => {
    if (!initializedRef.current || sql === storedRef.current) {
      return;
    }
    setDraftStatus('idle');
    const timer = window.setTimeout(() => {
      timerRef.current = null;
      saveDraft(sql, false);
    }, DRAFT_DEBOUNCE_MS);
    timerRef.current = timer;
    return () => {
      window.clearTimeout(timer);
      if (timerRef.current === timer) {
        timerRef.current = null;
      }
    };
  }, [saveDraft, sql]);

  // 离开页面时，没等到防抖的输入立即存成草稿；请求带 keepalive，页面卸载后也发得出去。
  useEffect(() => {
    const flush = (): void => {
      if (!initializedRef.current || sqlRef.current === storedRef.current) {
        return;
      }
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
      saveDraft(sqlRef.current, true);
    };
    const onVisibilityChange = (): void => {
      if (document.visibilityState === 'hidden') {
        flush();
      }
    };
    window.addEventListener('pagehide', flush);
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      window.removeEventListener('pagehide', flush);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [saveDraft]);

  const open = useCallback(
    (id: string) => {
      if (id === selectedId) {
        return;
      }
      void navigate({ to: '/sql', search: { query: id } });
    },
    [navigate, selectedId],
  );

  const clearSelection = useCallback(() => {
    void navigate({ to: '/sql', search: {} });
  }, [navigate]);

  return {
    sql,
    ready,
    setSql,
    saved,
    selected,
    missing,
    dirty,
    open,
    clearSelection,
    draftStatus,
  };
}
