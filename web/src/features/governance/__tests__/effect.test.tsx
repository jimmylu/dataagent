import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { renderApp } from '@/test/utils';
import { governanceBackend } from './backend';

function previewRegion(): HTMLElement {
  return screen.getByRole('region', { name: '权限效果预览' });
}

async function preview(
  user: ReturnType<typeof userEvent.setup>,
  userId: string,
  table: string,
): Promise<HTMLElement> {
  const region = previewRegion();
  await user.selectOptions(within(region).getByRole('combobox', { name: '预览用户' }), userId);
  await user.clear(within(region).getByRole('combobox', { name: '预览表' }));
  await user.type(within(region).getByRole('combobox', { name: '预览表' }), table);
  await user.click(within(region).getByRole('button', { name: '预览效果' }));
  return region;
}

describe('治理：权限效果预览', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('选择用户与表：显示是否允许、生效的行过滤与被掩码的列', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    const region = await preview(user, 'bob', 'sales.customers');

    expect(await within(region).findByText('允许访问')).toBeInTheDocument();
    expect(within(region).getByText('sales_east')).toBeInTheDocument();
    expect(within(region).getByText(/region = 'east'/)).toBeInTheDocument();
    const masks = within(region).getByRole('table', { name: '被掩码的列' });
    expect(within(masks).getByRole('row', { name: /phone/ })).toHaveTextContent("'***'");

    const request = backend.stub.find((item) => item.path === '/api/v1/policy/effect');
    expect(request?.search.get('user_id')).toBe('bob');
    expect(request?.search.get('table')).toBe('sales.customers');
  });

  it('没有任何权限：显示该用户无权访问该表', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    const region = await preview(user, 'dave', 'sales.orders');

    expect(await within(region).findByText('无权访问')).toBeInTheDocument();
    expect(within(region).getByText('该用户无权访问这张表。')).toBeInTheDocument();
    expect(within(region).queryByRole('table', { name: '被掩码的列' })).not.toBeInTheDocument();
  });

  it('用户或表不存在：显示未找到', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    const region = await preview(user, 'bob', 'sales.unknown');

    const alert = await within(region).findByRole('alert');
    expect(alert).toHaveTextContent('未找到');
  });

  it('没有行过滤与掩码时说明没有', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    const region = await preview(user, 'alice', 'sales.orders');

    expect(await within(region).findByText('允许访问')).toBeInTheDocument();
    expect(within(region).getByText('无行过滤')).toBeInTheDocument();
    expect(within(region).getByText('无掩码列')).toBeInTheDocument();
  });

  it('修改所属组并保存后：预览按新的组重新计算', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    const region = await preview(user, 'bob', 'sales.customers');
    expect(await within(region).findByText('允许访问')).toBeInTheDocument();

    const bob = screen.getByRole('button', { name: '删除用户 bob' }).closest('tr');
    if (!bob) {
      throw new Error('bob 不在表格里');
    }
    await user.click(within(bob).getByRole('checkbox', { name: 'bob 所属组 sales_east' }));
    await user.click(within(bob).getByRole('checkbox', { name: 'bob 所属组 no_access' }));
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(within(region).getByText('无权访问')).toBeInTheDocument());
    expect(within(region).queryByText('允许访问')).not.toBeInTheDocument();
  });

  it('没有选全用户与表：提示先选择，不发请求', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const region = await screen.findByRole('region', { name: '权限效果预览' });

    await user.click(within(region).getByRole('button', { name: '预览效果' }));

    expect(await within(region).findByText('请选择用户和表')).toBeInTheDocument();
    expect(backend.stub.count((item) => item.path === '/api/v1/policy/effect')).toBe(0);
  });
});
