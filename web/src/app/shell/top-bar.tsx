import { PanelRight, Search } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Breadcrumbs } from './breadcrumbs';
import { IdentitySwitcher } from './identity-switcher';

interface TopBarProps {
  codePanelOpen: boolean;
  onToggleCodePanel: () => void;
  onOpenCommand: () => void;
}

export function TopBar({ codePanelOpen, onToggleCodePanel, onOpenCommand }: TopBarProps) {
  return (
    <header className="flex h-12 shrink-0 items-center gap-3 border-b border-border bg-background px-4">
      <Breadcrumbs />
      <div className="ml-auto flex shrink-0 items-center gap-2">
        <Button variant="outline" size="sm" onClick={onOpenCommand} title="命令面板（⌘K）">
          <Search />
          <span>搜索或跳转</span>
          <kbd className="font-mono text-xs text-muted-foreground">⌘K</kbd>
        </Button>
        <IdentitySwitcher />
        <Button
          variant="ghost"
          size="sm"
          aria-pressed={codePanelOpen}
          onClick={onToggleCodePanel}
          title="Genie Code（⌘J）"
        >
          <PanelRight />
          <span>Genie Code</span>
        </Button>
      </div>
    </header>
  );
}
