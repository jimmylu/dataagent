import { expect, test } from '@playwright/test';

/**
 * 关键路径二：在仪表盘页用 Genie Code 生成组件。
 * 假模型（`tests/e2e/model.py`）在仪表盘页收到消息后调用 `dashboard.add_widget`，
 * 面板显示步骤，页面收到资源变更后自行刷新。
 */
test('在仪表盘页用 Genie Code 生成组件', async ({ page }) => {
  await page.goto('/dashboards');
  await page
    .getByRole('list', { name: '仪表盘' })
    .getByRole('button', { name: /^销售总览/ })
    .click();
  await expect(page).toHaveURL(/\/dashboards\?id=sample-sales-overview/);
  const main = page.getByRole('main');
  await expect(main.getByRole('region', { name: '各区客户数' })).toBeVisible();

  await page.getByRole('button', { name: 'Genie Code' }).click();
  const panel = page.getByRole('complementary', { name: 'Genie Code 面板' });
  await expect(panel.getByText('仪表盘', { exact: true })).toBeVisible();
  const composer = panel.getByRole('textbox', { name: 'Genie Code 消息' });
  await composer.fill('加一个各地区客户数的柱状图');
  await composer.press('Enter');

  // 面板里出现步骤：动作名称、入参摘要与结果摘要。面板会保留此前的对话，所以只看最新一轮。
  const turn = panel.locator('[data-slot="code-turn"]').last();
  const step = turn.locator('[data-slot="code-step"]');
  await expect(step).toContainText('dashboard.add_widget');
  await expect(step).toContainText('添加组件 各地区客户数');

  // 页面随之更新：不用手动刷新，仪表盘上出现这个组件并显示数据。
  const widget = main.getByRole('region', { name: '各地区客户数' });
  await expect(widget).toBeVisible();
  await expect(widget.getByRole('img', { name: /柱状图/ })).toBeVisible();
});
