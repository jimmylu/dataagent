import { expect, test } from '@playwright/test';

/**
 * 空 smoke 用例：壳能起来、根路径落在问数页、六个产品面都在导航里。
 * 不依赖后端；真正的关键路径用例在后续分组加入。
 */
test('工作台壳能起来并落在问数页', async ({ page }) => {
  await page.goto('/');

  await expect(page).toHaveURL(/\/chat$/);

  const nav = page.getByRole('navigation', { name: '主导航' });
  await expect(nav.getByRole('link')).toHaveCount(6);
  await expect(page.getByRole('heading', { level: 1, name: '问数' })).toBeVisible();
  await expect(nav.getByRole('link', { name: '问数' })).toHaveAttribute('aria-current', 'page');
});
