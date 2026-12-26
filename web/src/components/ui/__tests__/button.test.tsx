import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Button } from '../button';

describe('Button', () => {
  it('默认渲染为 button 元素并带默认变体类', () => {
    render(<Button>运行</Button>);
    const button = screen.getByRole('button', { name: '运行' });
    expect(button).toHaveAttribute('type', 'button');
    expect(button).toHaveClass('bg-primary', 'h-control');
  });

  it('变体与尺寸决定类名', () => {
    render(
      <Button variant="outline" size="sm">
        取消
      </Button>,
    );
    const button = screen.getByRole('button', { name: '取消' });
    expect(button).toHaveClass('border', 'border-border', 'h-7');
    expect(button).not.toHaveClass('bg-primary');
  });

  it('asChild 时把样式交给子元素', () => {
    render(
      <Button asChild>
        <a href="/chat">问数</a>
      </Button>,
    );
    const link = screen.getByRole('link', { name: '问数' });
    expect(link).toHaveClass('bg-primary');
    expect(link).toHaveAttribute('href', '/chat');
  });

  it('点击触发 onClick；禁用时不触发', async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    const { rerender } = render(<Button onClick={onClick}>重试</Button>);
    await user.click(screen.getByRole('button', { name: '重试' }));
    expect(onClick).toHaveBeenCalledTimes(1);

    rerender(
      <Button onClick={onClick} disabled>
        重试
      </Button>,
    );
    await user.click(screen.getByRole('button', { name: '重试' }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});
