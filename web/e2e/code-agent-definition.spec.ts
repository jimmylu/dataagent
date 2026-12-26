import { expect, test } from '@playwright/test';

/**
 * 关键路径三：在 Agent 构建页用 Genie Code 对话式生成定义。
 * 假模型（`tests/e2e/model.py`）在 Agent 构建页先调用 `agent.update_definition` 填草稿，
 * 再调用 `agent.save` 保存；表单随草稿更新，保存后定义出现在已注册列表里。
 */
test('在 Agent 构建页用 Genie Code 对话式生成定义', async ({ page }) => {
  await page.goto('/agents');
  await page.getByRole('button', { name: '新建 Agent' }).click();
  const dialog = page.getByRole('dialog', { name: '新建 Agent' });
  await dialog.getByLabel('标识').fill('returns');
  await dialog.getByLabel('名称').fill('待配置');
  await dialog.getByRole('button', { name: '创建' }).click();
  await expect(page).toHaveURL(/\/agents\?id=returns/);

  const main = page.getByRole('main');
  await expect(main.getByLabel('名称')).toHaveValue('待配置');

  await page.getByRole('button', { name: 'Genie Code' }).click();
  const panel = page.getByRole('complementary', { name: 'Genie Code 面板' });
  await expect(panel.getByText('Agent 构建器', { exact: true })).toBeVisible();
  const composer = panel.getByRole('textbox', { name: 'Genie Code 消息' });
  await composer.fill('帮我配置一个退货分析 agent');
  await composer.press('Enter');

  // 表单字段被填充为生成的定义。
  await expect(main.getByLabel('名称')).toHaveValue('退货分析');
  await expect(main.getByLabel('描述')).toHaveValue('退货原因与趋势分析');
  // 面板里两步：先填草稿，再保存。面板会保留此前的对话，所以只看最新一轮。
  const turn = panel.locator('[data-slot="code-turn"]').last();
  await expect(turn.getByText('agent.update_definition')).toBeVisible();
  await expect(turn.getByText('agent.save')).toBeVisible();

  // 保存后出现在已注册列表里。
  const registered = main.getByRole('table', { name: '已注册的 Agent' });
  await expect(registered.getByRole('row', { name: /returns/ })).toContainText('退货分析');
});
