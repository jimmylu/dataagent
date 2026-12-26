import { resolve } from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const apiTarget = process.env.GENIE_API_TARGET ?? 'http://127.0.0.1:8000';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      // Vite 默认以当前工作目录（web/）为 root。
      '@': resolve(process.cwd(), 'src'),
    },
  },
  server: {
    port: 5173,
    // 开发时把 /api 代理到 FastAPI（genie serve）；SSE 走同一代理，流式不经缓冲。
    proxy: {
      '/api': {
        target: apiTarget,
        changeOrigin: true,
      },
    },
  },
  // 生产构建产物固定为 web/dist，由 genie serve 直接托管。
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: true,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.{test,spec}.{ts,tsx}'],
    css: false,
    restoreMocks: true,
    // 45 个测试文件默认各起一个隔离 worker，会把机器压到 CPU 饥饿并击穿下面的时间预算；
    // 本地与 CI 统一钉在 2 个 worker，不按环境变量分支。
    maxWorkers: 2,
    // 长表单的交互用例逐字输入、还要等防抖保存，机器忙的时候远超默认的 5 秒。
    testTimeout: 30_000,
  },
});
