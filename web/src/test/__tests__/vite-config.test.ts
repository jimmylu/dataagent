import { describe, expect, it } from 'vitest';
import config from '../../../vite.config';

describe('Vite 配置', () => {
  it('开发时把 /api 代理到 FastAPI', () => {
    expect(config.server?.proxy?.['/api']).toMatchObject({
      target: 'http://127.0.0.1:8000',
      changeOrigin: true,
    });
  });

  it('生产构建产物固定在 web/dist，由 genie serve 托管', () => {
    expect(config.build?.outDir).toBe('dist');
    expect(config.build?.emptyOutDir).toBe(true);
  });

  it('单元测试跑在 jsdom 里', () => {
    expect(config.test?.environment).toBe('jsdom');
    expect(config.test?.setupFiles).toEqual(['./src/test/setup.ts']);
  });
});
