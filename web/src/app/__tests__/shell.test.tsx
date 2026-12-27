import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { productSurfaces } from '@/app/routes';
import { installMatchMedia } from '@/test/match-media';
import { renderApp } from '@/test/utils';

describe('工作台导航', () => {
  it('打开工作台首页：六个产品面都在导航里，并落在问数页面', async () => {
    const { router } = renderApp({ initialEntries: ['/'] });

    const nav = await screen.findByRole('navigation', { name: '主导航' });
    expect(within(nav).getAllByRole('link')).toHaveLength(6);
    for (const surface of productSurfaces) {
      expect(within(nav).getByRole('link', { name: surface.label })).toBeInTheDocument();
    }

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    expect(screen.getByRole('heading', { level: 1, name: '问数' })).toBeInTheDocument();
    expect(within(nav).getByRole('link', { name: '问数' })).toHaveAttribute('aria-current', 'page');
  });

  it('点击另一个产品面：主内容区切换，导航高亮与地址同步', async () => {
    const user = userEvent.setup();
    const { router } = renderApp({ initialEntries: ['/chat'] });
    const nav = await screen.findByRole('navigation', { name: '主导航' });

    await user.click(within(nav).getByRole('link', { name: 'SQL 工作区' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/sql'));
    expect(screen.getByRole('heading', { level: 1, name: 'SQL 工作区' })).toBeInTheDocument();
    expect(within(nav).getByRole('link', { name: 'SQL 工作区' })).toHaveAttribute(
      'aria-current',
      'page',
    );
    expect(within(nav).getByRole('link', { name: '问数' })).not.toHaveAttribute('aria-current');
  });

  it('浏览器前进与后退：页面回到地址对应的产品面', async () => {
    const user = userEvent.setup();
    const { router } = renderApp({ initialEntries: ['/chat'] });
    const nav = await screen.findByRole('navigation', { name: '主导航' });

    await user.click(within(nav).getByRole('link', { name: '数据目录' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/catalog'));

    act(() => {
      router.history.back();
    });
    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    expect(screen.getByRole('heading', { level: 1, name: '问数' })).toBeInTheDocument();

    act(() => {
      router.history.forward();
    });
    await waitFor(() => expect(router.state.location.pathname).toBe('/catalog'));
    expect(screen.getByRole('heading', { level: 1, name: '数据目录' })).toBeInTheDocument();
  });

  it('未知地址显示未找到页面并提供回工作台的入口', async () => {
    renderApp({ initialEntries: ['/nope'] });
    expect(
      await screen.findByRole('heading', { level: 1, name: '页面不存在' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('link', { name: '回到问数' })).toHaveAttribute('href', '/chat');
  });
});

describe('面包屑', () => {
  it('显示当前产品面', async () => {
    renderApp({ initialEntries: ['/dashboards'] });
    const crumbs = await screen.findByRole('navigation', { name: '面包屑' });
    expect(within(crumbs).getByText('工作台')).toBeInTheDocument();
    expect(within(crumbs).getByText('仪表盘')).toHaveAttribute('aria-current', 'page');
  });

  it('地址带选中对象时把对象也列出来', async () => {
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });
    const crumbs = await screen.findByRole('navigation', { name: '面包屑' });
    expect(within(crumbs).getByText('数据目录')).toBeInTheDocument();
    expect(within(crumbs).getByText('sales.orders')).toHaveAttribute('aria-current', 'page');
  });
});

describe('侧边导航折叠', () => {
  it('窄窗口：折叠为图标栏，主内容区仍可完整显示', async () => {
    const media = installMatchMedia(800);
    try {
      renderApp({ initialEntries: ['/chat'] });
      const nav = await screen.findByRole('navigation', { name: '主导航' });

      expect(nav).toHaveAttribute('data-collapsed', 'true');
      expect(within(nav).queryByText('问数')).not.toBeInTheDocument();
      expect(within(nav).getByRole('link', { name: '问数' })).toBeInTheDocument();
      expect(screen.getByRole('main')).toHaveClass('min-w-0');
    } finally {
      media.restore();
    }
  });

  it('恢复宽窗口：导航回到带文字的完整形态', async () => {
    const media = installMatchMedia(800);
    try {
      renderApp({ initialEntries: ['/chat'] });
      const nav = await screen.findByRole('navigation', { name: '主导航' });
      expect(nav).toHaveAttribute('data-collapsed', 'true');

      media.setWidth(1440);

      await waitFor(() => expect(nav).toHaveAttribute('data-collapsed', 'false'));
      expect(within(nav).getByText('问数')).toBeInTheDocument();
    } finally {
      media.restore();
    }
  });

  it('窄窗口：不显示点击后没有变化的折叠按钮；回到宽窗口后恢复', async () => {
    const media = installMatchMedia(800);
    try {
      renderApp({ initialEntries: ['/chat'] });
      const nav = await screen.findByRole('navigation', { name: '主导航' });
      expect(nav).toHaveAttribute('data-collapsed', 'true');

      expect(within(nav).queryByRole('button', { name: '展开导航' })).not.toBeInTheDocument();
      expect(within(nav).queryByRole('button', { name: '折叠导航' })).not.toBeInTheDocument();

      media.setWidth(1440);

      await waitFor(() => expect(nav).toHaveAttribute('data-collapsed', 'false'));
      expect(within(nav).getByRole('button', { name: '折叠导航' })).toBeInTheDocument();
    } finally {
      media.restore();
    }
  });

  it('宽窗口下可手动折叠与展开', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    const nav = await screen.findByRole('navigation', { name: '主导航' });
    expect(nav).toHaveAttribute('data-collapsed', 'false');

    await user.click(screen.getByRole('button', { name: '折叠导航' }));
    expect(nav).toHaveAttribute('data-collapsed', 'true');

    await user.click(screen.getByRole('button', { name: '展开导航' }));
    expect(nav).toHaveAttribute('data-collapsed', 'false');
  });
});

describe('Genie Code 面板', () => {
  it('默认关闭，快捷键 ⌘J 打开与关闭', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await screen.findByRole('navigation', { name: '主导航' });
    expect(
      screen.queryByRole('complementary', { name: 'Genie Code 面板' }),
    ).not.toBeInTheDocument();

    await user.keyboard('{Meta>}j{/Meta}');
    expect(
      await screen.findByRole('complementary', { name: 'Genie Code 面板' }),
    ).toBeInTheDocument();

    await user.keyboard('{Meta>}j{/Meta}');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Genie Code' })).toHaveAttribute(
        'aria-pressed',
        'false',
      ),
    );
    expect(
      screen.queryByRole('complementary', { name: 'Genie Code 面板' }),
    ).not.toBeInTheDocument();
  });

  it('Ctrl+J 同样生效', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await screen.findByRole('navigation', { name: '主导航' });

    await user.keyboard('{Control>}j{/Control}');
    expect(
      await screen.findByRole('complementary', { name: 'Genie Code 面板' }),
    ).toBeInTheDocument();
  });
});
