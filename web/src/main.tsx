import '@fontsource-variable/inter';
import '@fontsource-variable/jetbrains-mono';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { AppProviders } from './app/providers';
import { createAppQueryClient } from './app/query-client';
import { createAppRouter } from './app/router';
import { applyTheme } from './lib/theme';
import './styles/index.css';

const container = document.getElementById('root');
if (!container) {
  throw new Error('缺少 #root 挂载节点');
}

// token 在首次渲染前写到 :root，避免首屏出现无主题的闪烁。
applyTheme();

const queryClient = createAppQueryClient();
const router = createAppRouter();

createRoot(container).render(
  <StrictMode>
    <AppProviders queryClient={queryClient} router={router} />
  </StrictMode>,
);
