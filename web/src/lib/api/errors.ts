/** 后端统一错误体：`{"error": {"code", "message", "details"}}`。 */
interface ApiErrorBody {
  error?: {
    code?: unknown;
    message?: unknown;
    details?: unknown;
  };
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details?: unknown;

  constructor(status: number, code: string, message: string, details?: unknown) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.details = details;
  }

  /** 从失败响应解析错误体；不是统一形状时回退为 HTTP_<status>。 */
  static async fromResponse(response: Response): Promise<ApiError> {
    const fallback = new ApiError(
      response.status,
      `HTTP_${response.status}`,
      `请求失败（${response.status} ${response.statusText}）`.trim(),
    );

    let text: string;
    try {
      text = await response.text();
    } catch {
      return fallback;
    }
    if (!text) {
      return fallback;
    }

    let body: unknown;
    try {
      body = JSON.parse(text);
    } catch {
      return new ApiError(
        response.status,
        `HTTP_${response.status}`,
        `请求失败（${response.status}）：${text.slice(0, 200)}`,
      );
    }

    const error = (body as ApiErrorBody | null)?.error;
    if (error && typeof error.code === 'string' && typeof error.message === 'string') {
      return new ApiError(response.status, error.code, error.message, error.details);
    }
    return fallback;
  }
}

export function isApiError(value: unknown): value is ApiError {
  return value instanceof ApiError;
}

/** 401：服务端判定当前身份不存在。 */
export function isIdentityError(value: unknown): boolean {
  return isApiError(value) && value.status === 401;
}
