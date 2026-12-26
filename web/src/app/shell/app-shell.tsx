import { Outlet } from '@tanstack/react-router';
import { useCallback } from 'react';
import { CodePanel } from '@/features/code/code-panel';
import { useHotkey } from '@/lib/hotkeys';
import { useMediaQuery } from '@/lib/use-media-query';
import { useUiStore } from '../state/ui';
import { CommandPalette } from './command-palette';
import { Sidebar } from './sidebar';
import { TopBar } from './top-bar';

/** 窗口宽度低于该值时侧边导航折叠为图标栏。 */
export const NARROW_VIEWPORT_QUERY = '(max-width: 1023px)';

export function AppShell() {
  const isNarrow = useMediaQuery(NARROW_VIEWPORT_QUERY);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const codePanelOpen = useUiStore((state) => state.codePanelOpen);
  const setCodePanelOpen = useUiStore((state) => state.setCodePanelOpen);
  const setCommandOpen = useUiStore((state) => state.setCommandOpen);

  const toggleCodePanel = useCallback(() => {
    setCodePanelOpen(!useUiStore.getState().codePanelOpen);
  }, [setCodePanelOpen]);

  const toggleCommand = useCallback(() => {
    setCommandOpen(!useUiStore.getState().commandOpen);
  }, [setCommandOpen]);

  useHotkey({ key: 'j', mod: true }, toggleCodePanel);
  useHotkey({ key: 'k', mod: true }, toggleCommand);

  return (
    <div className="flex h-screen w-full overflow-hidden bg-background text-foreground">
      <Sidebar collapsed={isNarrow || sidebarCollapsed} forced={isNarrow} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar
          codePanelOpen={codePanelOpen}
          onToggleCodePanel={toggleCodePanel}
          onOpenCommand={() => setCommandOpen(true)}
        />
        <main id="main-content" className="min-w-0 flex-1 overflow-auto">
          <Outlet />
        </main>
      </div>
      <CodePanel />
      <CommandPalette />
    </div>
  );
}
