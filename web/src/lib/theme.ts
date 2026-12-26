/**
 * 设计 token：深色控制台的唯一主题。
 *
 * 这里是 token 的唯一来源；`applyTheme()` 在应用启动时把它们写成
 * `:root` 上的 CSS 变量，`styles/index.css` 再把 Tailwind 的语义类
 * （bg-background、border-border、font-mono、h-control……）映射到这些变量。
 * 组件里不写死颜色。
 */

export interface ThemeTokens {
  name: 'dark';
  colorScheme: 'dark';
  colors: Record<string, string>;
  fonts: { sans: string; mono: string };
  radius: { sm: string; md: string; lg: string };
  density: { controlHeight: string; rowHeight: string };
}

export const theme = {
  name: 'dark',
  colorScheme: 'dark',
  colors: {
    background: '#0a0a0b',
    foreground: '#ededef',
    card: '#0e0e10',
    'card-foreground': '#ededef',
    popover: '#121214',
    'popover-foreground': '#ededef',
    primary: '#f4f4f5',
    'primary-foreground': '#0a0a0b',
    secondary: '#1a1a1e',
    'secondary-foreground': '#e4e4e7',
    muted: '#16161a',
    'muted-foreground': '#8b8b93',
    accent: '#1c1c21',
    'accent-foreground': '#f4f4f5',
    destructive: '#e5484d',
    'destructive-foreground': '#ffffff',
    success: '#3ecf8e',
    warning: '#f5a524',
    info: '#5b8def',
    border: '#1f1f23',
    input: '#26262b',
    ring: '#3f3f46',
    // 图表分类色：固定顺序、按序分配、不循环。深色表面上按 OKLCH 明度带、色度下限、
    // 色觉障碍相邻色差（ΔE ≥ 8）、正常视觉下限（ΔE ≥ 15）与 3:1 对比度校验过。
    'chart-1': '#338ced',
    'chart-2': '#e76624',
    'chart-3': '#00a888',
    'chart-4': '#d28e05',
    'chart-5': '#e24d8b',
    'chart-6': '#0aac23',
    'chart-7': '#9887ef',
    'chart-8': '#eb6263',
  },
  fonts: {
    sans: '"Inter Variable", Inter, system-ui, -apple-system, "PingFang SC", "Microsoft YaHei", sans-serif',
    mono: '"JetBrains Mono Variable", "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace',
  },
  radius: {
    sm: '0.25rem',
    md: '0.375rem',
    lg: '0.5rem',
  },
  density: {
    controlHeight: '2rem',
    rowHeight: '2rem',
  },
} as const satisfies ThemeTokens;

export type Theme = typeof theme;

/** token 对应的 CSS 变量名与取值。 */
export function cssVariables(tokens: ThemeTokens = theme): Record<string, string> {
  const variables: Record<string, string> = {};
  for (const [name, value] of Object.entries(tokens.colors)) {
    variables[`--${name}`] = value;
  }
  variables['--genie-font-sans'] = tokens.fonts.sans;
  variables['--genie-font-mono'] = tokens.fonts.mono;
  variables['--genie-radius-sm'] = tokens.radius.sm;
  variables['--genie-radius-md'] = tokens.radius.md;
  variables['--genie-radius-lg'] = tokens.radius.lg;
  variables['--genie-control-height'] = tokens.density.controlHeight;
  variables['--genie-row-height'] = tokens.density.rowHeight;
  return variables;
}

export function applyTheme(
  root: HTMLElement = document.documentElement,
  tokens: ThemeTokens = theme,
): void {
  for (const [name, value] of Object.entries(cssVariables(tokens))) {
    root.style.setProperty(name, value);
  }
  root.style.setProperty('color-scheme', tokens.colorScheme);
  root.classList.add('dark');
  root.dataset.theme = tokens.name;
}
