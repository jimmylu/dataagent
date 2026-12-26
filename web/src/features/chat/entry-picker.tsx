import type { AgentSummary, ChatEntry } from '@/lib/api';
import { cn } from '@/lib/utils';

export interface EntryChoice {
  entry: ChatEntry;
  agentId: string | null;
}

export interface EntryPickerProps {
  agents: readonly AgentSummary[];
  value: EntryChoice;
  onChange: (choice: EntryChoice) => void;
}

const ONE: EntryChoice = { entry: 'one', agentId: null };

/** 入口选择：Genie One 与当前身份可访问的每个 agent。 */
export function EntryPicker({ agents, value, onChange }: EntryPickerProps) {
  const options: { choice: EntryChoice; name: string; hint: string }[] = [
    { choice: ONE, name: 'Genie One', hint: '路由：自动委派给合适的 agent' },
    ...agents.map((agent) => ({
      choice: { entry: 'agent' as const, agentId: agent.id },
      name: agent.name,
      hint: agent.description,
    })),
  ];

  return (
    <div role="radiogroup" aria-label="选择入口" className="flex flex-col gap-1">
      {options.map((option) => {
        const checked =
          value.entry === option.choice.entry && value.agentId === option.choice.agentId;
        return (
          <label
            key={`${option.choice.entry}:${option.choice.agentId ?? ''}`}
            className={cn(
              'flex cursor-pointer items-start gap-2 rounded-md border border-border px-3 py-2 transition-colors',
              'hover:bg-accent',
              checked && 'bg-accent',
            )}
          >
            <input
              type="radio"
              name="chat-entry"
              className="mt-1 accent-foreground"
              checked={checked}
              onChange={() => onChange(option.choice)}
            />
            <span className="flex min-w-0 flex-col">
              <span className="text-sm text-foreground">{option.name}</span>
              <span className="text-xs text-muted-foreground">{option.hint}</span>
            </span>
          </label>
        );
      })}
    </div>
  );
}
