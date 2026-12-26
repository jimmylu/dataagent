import { expect, test } from '@playwright/test';

/**
 * 关键路径一：问数得到结果，把结果加入仪表盘。
 * 后端注入规则式假模型（`tests/e2e/model.py`）：Genie One 委派给销售分析 agent，
 * agent 执行一条按地区统计客户数的查询。
 */
test('问数后把结果加入新建的仪表盘', async ({ page }) => {
  await page.goto('/chat');

  await page.getByRole('button', { name: '新建会话' }).click();
  const composer = page.getByRole('textbox', { name: '提问' });
  await composer.fill('各地区客户数');
  await composer.press('Enter');

  // 命中的 agent、SQL 与结果依次出现。
  await expect(page.getByText('已委派给 销售分析')).toBeVisible();
  await expect(page.getByText('SELECT region, COUNT(*) AS n FROM sales.customers')).toBeVisible();
  const result = page.getByRole('table');
  await expect(result.getByRole('columnheader', { name: 'region' })).toBeVisible();
  await expect(result.getByRole('cell', { name: 'east' })).toBeVisible();

  // 以图表视图加入：组件类型与映射取自当前图表。
  await page.getByRole('button', { name: '图表' }).click();
  await page.getByRole('button', { name: '加入仪表盘' }).click();
  const dialog = page.getByRole('dialog', { name: '加入仪表盘' });
  await expect(dialog.getByLabel('组件类型')).toHaveValue('bar');
  await dialog.getByRole('radio', { name: '新建仪表盘' }).check();
  await dialog.getByLabel('仪表盘名称').fill('客户洞察');
  await dialog.getByRole('button', { name: '加入' }).click();

  // 新建的仪表盘就是目的地：加入后直接打开它，组件已经在上面。
  await expect(page).toHaveURL(/\/dashboards\?id=/);
  await expect(page.getByRole('region', { name: '各地区客户数' })).toBeVisible();
});
