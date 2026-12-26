import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { renderApp } from '@/test/utils';
import { applyTheme, cssVariables, theme } from '../theme';

// vitest 的根目录是 web/。
const srcDir = join(process.cwd(), 'src');

function hexToLuminance(hex: string): number {
  const value = hex.replace('#', '');
  const channels = [0, 2, 4].map((offset) => {
    const channel = Number.parseInt(value.slice(offset, offset + 2), 16) / 255;
    return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function sourceFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((entry) => {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      return entry === '__tests__' ? [] : sourceFiles(path);
    }
    return /\.tsx?$/.test(entry) ? [path] : [];
  });
}

describe('设计 token', () => {
  beforeEach(() => {
    document.documentElement.removeAttribute('style');
    document.documentElement.className = '';
    delete document.documentElement.dataset.theme;
  });

  it('applyTheme 把全部 token 写到根元素并标记为深色', () => {
    const root = document.documentElement;
    applyTheme(root);

    expect(root.classList.contains('dark')).toBe(true);
    expect(root.dataset.theme).toBe('dark');
    expect(root.style.getPropertyValue('color-scheme')).toBe('dark');
    for (const [name, value] of Object.entries(cssVariables())) {
      expect(root.style.getPropertyValue(name), name).toBe(value);
    }
  });

  it('背景近黑、文字明亮、边框与背景可区分', () => {
    expect(hexToLuminance(theme.colors.background)).toBeLessThan(0.01);
    expect(hexToLuminance(theme.colors.foreground)).toBeGreaterThan(0.6);
    expect(hexToLuminance(theme.colors.border)).toBeGreaterThan(
      hexToLuminance(theme.colors.background),
    );
    expect(hexToLuminance(theme.colors['muted-foreground'])).toBeGreaterThan(0.15);
  });

  it('颜色都是 #rrggbb 形式的值', () => {
    for (const [name, value] of Object.entries(theme.colors)) {
      expect(value, name).toMatch(/^#[0-9a-f]{6}$/);
    }
  });

  it('字体自托管：正文 Inter，数字与代码 JetBrains Mono', () => {
    expect(theme.fonts.sans).toContain('"Inter Variable"');
    expect(theme.fonts.mono).toContain('"JetBrains Mono Variable"');
  });

  it('密度紧凑：控件与表格行高都是 2rem', () => {
    expect(theme.density.controlHeight).toBe('2rem');
    expect(theme.density.rowHeight).toBe('2rem');
  });

  it('index.css 把每个颜色 token 接到 Tailwind 的语义类上', () => {
    const css = readFileSync(join(srcDir, 'styles/index.css'), 'utf8');
    for (const name of Object.keys(theme.colors)) {
      expect(css, name).toContain(`--color-${name}: var(--${name});`);
    }
    expect(css).toContain('--font-sans: var(--genie-font-sans);');
    expect(css).toContain('--font-mono: var(--genie-font-mono);');
    expect(css).toContain('--spacing-control: var(--genie-control-height);');
    expect(css).toContain('--spacing-row: var(--genie-row-height);');
    expect(css).toContain('border-color: var(--border);');
  });
});

describe('深色控制台主题落到界面', () => {
  it('组件与页面源码里不写死颜色，只用 token 语义类', () => {
    const files = [
      ...sourceFiles(join(srcDir, 'components')),
      ...sourceFiles(join(srcDir, 'pages')),
      ...sourceFiles(join(srcDir, 'app')),
    ];
    expect(files.length).toBeGreaterThan(10);
    for (const file of files) {
      const source = readFileSync(file, 'utf8');
      expect(source, file).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
      expect(source, file).not.toMatch(/\b(rgb|rgba|hsl|hsla)\(/);
    }
  });

  it('不同产品面的背景、文字与边框样式一致', async () => {
    const chat = renderApp({ initialEntries: ['/chat'] });
    const chatNav = await chat.findByRole('navigation', { name: '主导航' });
    expect(chat.container.firstElementChild).toHaveClass('bg-background', 'text-foreground');
    expect(chatNav).toHaveClass('border-border', 'bg-card');
    chat.unmount();

    const catalog = renderApp({ initialEntries: ['/catalog'] });
    const catalogNav = await catalog.findByRole('navigation', { name: '主导航' });
    expect(catalog.container.firstElementChild).toHaveClass('bg-background', 'text-foreground');
    expect(catalogNav).toHaveClass('border-border', 'bg-card');
  });
});
