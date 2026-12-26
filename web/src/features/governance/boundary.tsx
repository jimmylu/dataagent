import { AsyncBoundary, type AsyncBoundaryProps } from '@/app/async-boundary';
import { ErrorState } from '@/components/feedback';
import { isApiError } from '@/lib/api';

/**
 * 治理页的数据区域：与 AsyncBoundary 相同的加载、错误与空状态，
 * 只是把 404 说成「未找到」（403 的「无权访问」与身份无效由 ErrorState 处理）。
 */
export function GovernanceBoundary<T>(props: AsyncBoundaryProps<T>) {
  const { query } = props;
  if (query.isError && isApiError(query.error) && query.error.status === 404) {
    return (
      <ErrorState
        error={query.error}
        title="未找到"
        onRetry={() => {
          void query.refetch();
        }}
      />
    );
  }
  return <AsyncBoundary {...props} />;
}
