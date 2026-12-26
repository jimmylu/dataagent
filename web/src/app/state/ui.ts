import { create } from 'zustand';

interface UiState {
  /** 用户手动折叠侧边导航（窄窗口下无论如何都折叠）。 */
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (collapsed: boolean) => void;
  codePanelOpen: boolean;
  setCodePanelOpen: (open: boolean) => void;
  commandOpen: boolean;
  setCommandOpen: (open: boolean) => void;
}

/** 纯界面状态：面板开关、命令面板等。 */
export const useUiStore = create<UiState>((set) => ({
  sidebarCollapsed: false,
  setSidebarCollapsed: (sidebarCollapsed) => set({ sidebarCollapsed }),
  codePanelOpen: false,
  setCodePanelOpen: (codePanelOpen) => set({ codePanelOpen }),
  commandOpen: false,
  setCommandOpen: (commandOpen) => set({ commandOpen }),
}));
