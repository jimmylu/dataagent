import type { ReactNode } from 'react';
import { EmptyState, ErrorState, LoadingState } from '@/components/feedback';
import { isIdentityError } from '@/lib/api';
import { IdentitySwitcher } from './shell/identity-switcher';

/** AsyncBoundary 只需要查询结果的这些字段，useQuery 的结果可直接传入。 */
export interface AsyncBoundaryQuery<T> {
  data: T | undefined;
  isPending: boolean;
  isError: boolean;
  error: unknown;
  refetch: () => unknown;
}

export interface AsyncBoundaryProps<T> {
  query: AsyncBoundaryQuery<T>;
  isEmpty?: (data: T) => boolean;
  /** 与最终布局一致的占位；默认列表骨架。 */
  loading?: ReactNode;
  empty?: ReactNode;
  children: (data: T) => ReactNode;
}

/**
 * 统一的加载占位、错误与重试、空状态：数据区域的加载、失败与空
 * 都只影响这一块，导航与其他区域保持可用。
 */
export function AsyncBoundary<T>({
  query,
  isEmpty,
  loading,
  empty,
  children,
}: AsyncBoundaryProps<T>) {
  if (query.isPending) {
    return <>{loading ?? <LoadingState />}</>;
  }

  if (query.isError) {
    return (
      <ErrorState
        error={query.error}
        onRetry={() => {
          void query.refetch();
        }}
        action={isIdentityError(query.error) ? <IdentitySwitcher /> : undefined}
      />
    );
  }

  const data = query.data as T;
  if (isEmpty?.(data)) {
    return <>{empty ?? <EmptyState title="暂无数据" />}</>;
  }
  return <>{children(data)}</>;
}
