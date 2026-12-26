import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { renderApp } from '@/test/utils';

describe('身份切换器', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('顶部显示当前身份，默认是 alice', async () => {
    renderApp({ initialEntries: ['/chat'] });

    expect(await screen.findByRole('button', { name: '当前身份：alice' })).toBeInTheDocument();
  });

  it('列出全部演示用户，选择后切换身份', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });

    await user.click(await screen.findByRole('button', { name: '当前身份：alice' }));

    const items = await screen.findAllByRole('menuitem');
    expect(items).toHaveLength(4);
    for (const id of ['alice', 'bob', 'carol', 'dave']) {
      expect(screen.getByRole('menuitem', { name: new RegExp(`^${id}`) })).toBeInTheDocument();
    }

    await user.click(screen.getByRole('menuitem', { name: /^bob/ }));

    expect(useIdentityStore.getState().userId).toBe('bob');
    await waitFor(() =>
      expect(screen.getByRole('button', { name: '当前身份：bob' })).toBeInTheDocument(),
    );
  });

  it('当前身份在菜单里有标记', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });

    await user.click(await screen.findByRole('button', { name: '当前身份：alice' }));
    const current = await screen.findByRole('menuitem', { name: /^alice/ });

    expect(current).toHaveAttribute('aria-current', 'true');
    expect(screen.getByRole('menuitem', { name: /^bob/ })).not.toHaveAttribute('aria-current');
  });
});
