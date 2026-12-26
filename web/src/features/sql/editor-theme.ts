import { EditorView } from '@uiw/react-codemirror';

/**
 * 编辑器的外观：底色、边框、字体与提示框都跟随主题变量；
 * 语法着色由 one-dark 的高亮样式提供（token 颜色来自库，不在这里写死）。
 */
export const sqlEditorTheme = EditorView.theme(
  {
    '&': {
      height: '100%',
      backgroundColor: 'var(--background)',
      color: 'var(--foreground)',
      fontSize: '0.8125rem',
    },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': {
      fontFamily: 'var(--genie-font-mono)',
      lineHeight: '1.6',
      overflow: 'auto',
    },
    '.cm-content': { padding: '0.5rem 0' },
    '.cm-gutters': {
      backgroundColor: 'var(--card)',
      color: 'var(--muted-foreground)',
      borderRight: '1px solid var(--border)',
    },
    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--muted)' },
    '.cm-selectionBackground, ::selection': { backgroundColor: 'var(--accent)' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--foreground)' },
    '.cm-panels': { backgroundColor: 'var(--card)', color: 'var(--foreground)' },
    '.cm-tooltip': {
      backgroundColor: 'var(--popover)',
      color: 'var(--popover-foreground)',
      border: '1px solid var(--border)',
    },
    '.cm-tooltip-autocomplete ul[role="listbox"] > li[aria-selected]': {
      backgroundColor: 'var(--accent)',
      color: 'var(--accent-foreground)',
    },
    '.cm-completionLabel': { fontFamily: 'var(--genie-font-mono)' },
  },
  { dark: true },
);
