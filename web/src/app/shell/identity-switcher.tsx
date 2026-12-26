import { Check, User } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { DEMO_USERS } from '@/lib/identity';
import { cn } from '@/lib/utils';
import { useIdentityStore } from '../state/identity';

/**
 * 顶部的身份切换器（演示级）：切换后所有查询按新身份重新拉取。
 * 真实部署时由平台身份体系替代。
 */
export function IdentitySwitcher() {
  const userId = useIdentityStore((state) => state.userId);
  const setUserId = useIdentityStore((state) => state.setUserId);

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" aria-label={`当前身份：${userId}`} title="演示级身份">
          <User />
          <span className="font-mono">{userId}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-64">
        <DropdownMenuLabel>演示身份（请求头 X-User-Id）</DropdownMenuLabel>
        <DropdownMenuSeparator />
        {DEMO_USERS.map((user) => (
          <DropdownMenuItem
            key={user.id}
            aria-current={user.id === userId ? 'true' : undefined}
            onSelect={() => setUserId(user.id)}
            className="items-start"
          >
            <Check className={cn('mt-0.5', user.id !== userId && 'opacity-0')} />
            <span className="flex min-w-0 flex-col">
              <span className="font-mono text-sm text-foreground">{user.id}</span>
              <span className="text-xs text-muted-foreground">{user.hint}</span>
            </span>
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
