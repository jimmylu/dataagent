import { isValidElement, type ReactNode, useState } from 'react';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { Button } from '@/components/ui/button';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { cn } from '@/lib/utils';

function nodeText(node: ReactNode): string {
  if (node === null || node === undefined || typeof node === 'boolean') {
    return '';
  }
  if (typeof node === 'string' || typeof node === 'number') {
    return String(node);
  }
  if (Array.isArray(node)) {
    return node.map(nodeText).join('');
  }
  if (isValidElement(node)) {
    return nodeText((node.props as { children?: ReactNode }).children);
  }
  return '';
}

export interface CodeBlockProps {
  code: string;
  className?: string;
}

/** 代码块：等宽字体、可横向滚动，带复制按钮。 */
export function CodeBlock({ code, className }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);

  const copy = async (): Promise<void> => {
    const clipboard = navigator.clipboard;
    if (!clipboard) {
      // 剪贴板不可用（非安全上下文或权限被拒）：保持原样，不打断阅读。
      return;
    }
    try {
      await clipboard.writeText(code);
      setCopied(true);
    } catch {
      // 写入被拒绝：同样不显示已复制。
    }
  };

  return (
    <div
      data-slot="code-block"
      className={cn('overflow-hidden rounded-md border border-border bg-muted/40', className)}
    >
      <div className="flex items-center justify-end border-b border-border px-1">
        <Button variant="ghost" size="sm" onClick={() => void copy()}>
          {copied ? '已复制' : '复制'}
        </Button>
      </div>
      <pre className="overflow-x-auto px-3 py-2 font-mono text-xs leading-relaxed">
        <code>{code}</code>
      </pre>
    </div>
  );
}

export interface MarkdownProps {
  text: string;
  className?: string;
}

/** 回答里的 Markdown：标题、列表、表格与代码块按格式显示，代码块可复制。 */
export function MarkdownView({ text, className }: MarkdownProps) {
  return (
    <div data-slot="markdown" className={cn('text-sm leading-relaxed', className)}>
      <Markdown
        remarkPlugins={[remarkGfm]}
        components={{
          pre: ({ children }) => <CodeBlock code={nodeText(children).replace(/\n$/, '')} />,
          code: ({ children }) => (
            <code className="rounded-sm bg-muted px-1 py-0.5 font-mono text-xs">{children}</code>
          ),
          table: ({ children }) => <Table>{children}</Table>,
          thead: ({ children }) => <TableHeader>{children}</TableHeader>,
          tbody: ({ children }) => <TableBody>{children}</TableBody>,
          tr: ({ children }) => <TableRow>{children}</TableRow>,
          th: ({ children }) => <TableHead>{children}</TableHead>,
          td: ({ children }) => <TableCell>{children}</TableCell>,
          a: ({ children, href }) => (
            <a
              href={href}
              target="_blank"
              rel="noreferrer noopener"
              className="text-info underline underline-offset-2"
            >
              {children}
            </a>
          ),
          h1: ({ children }) => <h2 className="mt-2 text-base font-semibold">{children}</h2>,
          h2: ({ children }) => <h3 className="mt-2 text-sm font-semibold">{children}</h3>,
          h3: ({ children }) => <h4 className="mt-2 text-sm font-medium">{children}</h4>,
          p: ({ children }) => <p className="my-1.5 first:mt-0 last:mb-0">{children}</p>,
          ul: ({ children }) => <ul className="my-1.5 list-disc pl-5">{children}</ul>,
          ol: ({ children }) => <ol className="my-1.5 list-decimal pl-5">{children}</ol>,
          li: ({ children }) => <li className="my-0.5">{children}</li>,
          blockquote: ({ children }) => (
            <blockquote className="my-1.5 border-l-2 border-border pl-3 text-muted-foreground">
              {children}
            </blockquote>
          ),
        }}
      >
        {text}
      </Markdown>
    </div>
  );
}
