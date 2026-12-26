import { sql as sqlLanguage } from '@codemirror/lang-sql';
import CodeMirror, { EditorView } from '@uiw/react-codemirror';
import { useMemo } from 'react';
import type { SqlCompletion } from './completion';
import { ensureRangeRects } from './dom-range';
import { sqlEditorTheme } from './editor-theme';

// CodeMirror 测量文本需要 Range 的客户端矩形，jsdom 里缺失；缺失时补上（浏览器里无操作）。
ensureRangeRects();

export interface SqlEditorProps {
  value: string;
  onChange: (sql: string) => void;
  /** 当前身份可访问的表与列，补全用。 */
  completion: SqlCompletion;
}

/** SQL 编辑器：SQL 语法高亮，按当前身份可见的表与列补全。 */
export function SqlEditor({ value, onChange, completion }: SqlEditorProps) {
  const basicSetup = useMemo(() => ({ foldGutter: false, highlightActiveLine: false }), []);
  const extensions = useMemo(
    () => [
      sqlLanguage({ schema: completion.schema, tables: completion.tables }),
      EditorView.contentAttributes.of({
        'aria-label': 'SQL 编辑器',
        autocapitalize: 'off',
        autocorrect: 'off',
        spellcheck: 'false',
      }),
      sqlEditorTheme,
    ],
    [completion],
  );

  return (
    <CodeMirror
      value={value}
      onChange={onChange}
      extensions={extensions}
      basicSetup={basicSetup}
      theme="dark"
      className="h-full min-h-0"
      placeholder="-- 编写只读 SQL，按 ⌘/Ctrl + Enter 运行"
    />
  );
}
