import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { errorResponse, installFetch, jsonResponse } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import { SAMPLE_POLICY } from '@/test/workspace-backend';
import { governanceBackend } from './backend';

const NOTICE = '演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。';

describe('治理：页面骨架', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('地址里的 ?tab= 决定初始页签，切换页签写回地址', async () => {
    const user = userEvent.setup();
    governanceBackend();
    const { router } = renderApp({ initialEntries: ['/governance?tab=audit'] });

    expect(await screen.findByRole('region', { name: '审计日志' })).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: '用户' })).not.toBeInTheDocument();
    expect(screen.getByRole('tab', { name: '审计日志' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tab', { name: '策略' })).toHaveAttribute('aria-selected', 'false');

    await user.click(screen.getByRole('tab', { name: '策略' }));

    expect(await screen.findByRole('region', { name: '用户' })).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: '审计日志' })).not.toBeInTheDocument();
    await waitFor(() =>
      expect((router.state.location.search as { tab?: string }).tab).toBe('policy'),
    );
  });

  it('没有 ?tab= 时默认显示策略；方向键在页签之间切换', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });

    expect(await screen.findByRole('region', { name: '用户' })).toBeInTheDocument();

    screen.getByRole('tab', { name: '策略' }).focus();
    await user.keyboard('{ArrowRight}');

    expect(await screen.findByRole('region', { name: '审计日志' })).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: '审计日志' })).toHaveFocus();
  });

  it('策略加载失败：显示错误与重试，重试成功后显示策略', async () => {
    const user = userEvent.setup();
    let offline = true;
    installFetch((request) => {
      if (request.path === '/api/v1/policy') {
        if (offline) {
          offline = false;
          throw new TypeError('offline');
        }
        return jsonResponse({ demo: true, notice: NOTICE, policy: SAMPLE_POLICY });
      }
      return errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`);
    });
    renderApp({ initialEntries: ['/governance'] });

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('offline');
    await user.click(screen.getByRole('button', { name: '重试' }));

    expect(await screen.findByRole('region', { name: '用户' })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole('alert')).not.toBeInTheDocument());
  });

  it('策略为空：两个区域显示空状态，仍可添加', async () => {
    const user = userEvent.setup();
    governanceBackend({ policy: { users: {}, groups: {} } });
    renderApp({ initialEntries: ['/governance'] });

    expect(await screen.findByText('还没有用户')).toBeInTheDocument();
    expect(screen.getByText('还没有组')).toBeInTheDocument();

    await user.type(screen.getByRole('textbox', { name: '组名' }), 'analysts');
    await user.click(screen.getByRole('button', { name: '添加组' }));

    expect(await screen.findByRole('region', { name: '组 analysts' })).toBeInTheDocument();
    expect(screen.queryByText('还没有组')).not.toBeInTheDocument();
  });
});
