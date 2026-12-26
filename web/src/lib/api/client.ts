import { ApiError } from './errors';

export type QueryParams = Record<string, string | number | boolean | null | undefined>;

export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

export interface RequestOptions extends Omit<RequestInit, 'body' | 'method'> {
  method?: HttpMethod;
  /** JSON 序列化后的请求体。 */
  body?: unknown;
  query?: QueryParams;
}

export interface ApiClient {
  /** 当前身份，写进 X-User-Id。 */
  getUserId(): string;
  request<T>(path: string, options?: RequestOptions): Promise<T>;
  get<T>(path: string, options?: RequestOptions): Promise<T>;
  post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  delete<T>(path: string, options?: RequestOptions): Promise<T>;
}

export interface ApiClientOptions {
  /** 默认 `/api/v1`。 */
  baseUrl?: string;
  getUserId: () => string;
  /** 默认用全局 fetch；测试里可注入。 */
  fetchImpl?: typeof fetch;
}

export const DEFAULT_API_BASE_URL = '/api/v1';

export function buildUrl(baseUrl: string, path: string, query?: QueryParams): string {
  const base = baseUrl.replace(/\/$/, '');
  const suffix = path.startsWith('/') ? path : `/${path}`;
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query ?? {})) {
    if (value === undefined || value === null) {
      continue;
    }
    params.append(key, String(value));
  }
  const search = params.toString();
  return `${base}${suffix}${search ? `?${search}` : ''}`;
}

export function createApiClient(options: ApiClientOptions): ApiClient {
  const baseUrl = options.baseUrl ?? import.meta.env.VITE_API_BASE_URL ?? DEFAULT_API_BASE_URL;
  const getUserId = options.getUserId;
  // 每次调用都取全局 fetch，方便测试里替换。
  const doFetch: typeof fetch =
    options.fetchImpl ?? ((input, init) => globalThis.fetch(input, init));

  async function request<T>(path: string, requestOptions: RequestOptions = {}): Promise<T> {
    const { method = 'GET', body, query, headers, ...rest } = requestOptions;

    const requestHeaders = new Headers({
      Accept: 'application/json',
      'X-User-Id': getUserId(),
    });
    if (body !== undefined) {
      requestHeaders.set('Content-Type', 'application/json');
    }
    for (const [key, value] of new Headers(headers)) {
      requestHeaders.set(key, value);
    }

    const response = await doFetch(buildUrl(baseUrl, path, query), {
      ...rest,
      method,
      headers: requestHeaders,
      body: body === undefined ? undefined : JSON.stringify(body),
    });

    if (!response.ok) {
      throw await ApiError.fromResponse(response);
    }
    if (response.status === 204) {
      return undefined as T;
    }
    const text = await response.text();
    return (text ? JSON.parse(text) : undefined) as T;
  }

  return {
    getUserId,
    request,
    get: (path, requestOptions) => request(path, { ...requestOptions, method: 'GET' }),
    post: (path, body, requestOptions) =>
      request(path, { ...requestOptions, method: 'POST', body }),
    put: (path, body, requestOptions) => request(path, { ...requestOptions, method: 'PUT', body }),
    patch: (path, body, requestOptions) =>
      request(path, { ...requestOptions, method: 'PATCH', body }),
    delete: (path, requestOptions) => request(path, { ...requestOptions, method: 'DELETE' }),
  };
}
