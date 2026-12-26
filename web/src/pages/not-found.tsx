import { Link } from '@tanstack/react-router';
import { Button } from '@/components/ui/button';

export function NotFoundPage() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
      <h1 className="text-base font-semibold">页面不存在</h1>
      <p className="text-xs text-muted-foreground">这个地址不在六个产品面之内。</p>
      <Button asChild variant="secondary">
        <Link to="/chat">回到问数</Link>
      </Button>
    </div>
  );
}
