import { API_BASE_PATH } from "@/api/config";
import type { AuthContextValue } from "@/auth/AuthContext";

/** Matches the signature of `useAuth().authenticatedFetch` — every API
 * module needs it so a 401 transparently attempts one refresh-and-retry
 * (see AuthContext's doc comment); no module calls the bare `fetch`
 * itself. */
export type AuthenticatedFetch = AuthContextValue["authenticatedFetch"];

export interface ApiFieldError {
  field: string;
  code: string;
  message: string;
}

/** Thrown by every API module in this directory when the backend responds
 * with a non-2xx status. `code` is the stable machine-readable error code
 * (see `crates/api/src/error.rs`) — callers should switch on it rather
 * than pattern-match `message`, which is English and meant for logs, not
 * end users (Czech user-facing text is chosen by the caller from `code`). */
function isApiFieldError(value: unknown): value is ApiFieldError {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { field: unknown }).field === "string"
  );
}

export class ApiRequestError extends Error {
  code: string;
  /** The response's HTTP status, so a caller can tell apart e.g. a genuine
   * 404 from an "unknown_error" produced by a non-JSON 502/503 body. */
  status: number;
  fields?: ApiFieldError[];
  activeUnitCount?: number;

  constructor(code: string, message: string, status: number, details?: unknown) {
    super(message);
    this.name = "ApiRequestError";
    this.code = code;
    this.status = status;
    if (details && typeof details === "object") {
      const record = details as Record<string, unknown>;
      if (Array.isArray(record.fields) && record.fields.every(isApiFieldError)) {
        this.fields = record.fields;
      }
      if (typeof record.activeUnitCount === "number") {
        this.activeUnitCount = record.activeUnitCount;
      }
    }
  }
}

async function toApiRequestError(response: Response): Promise<ApiRequestError> {
  try {
    const body = (await response.json()) as {
      error?: { code?: string; message?: string; details?: unknown };
    };
    return new ApiRequestError(
      body.error?.code ?? "unknown_error",
      body.error?.message ?? "Request failed.",
      response.status,
      body.error?.details,
    );
  } catch {
    return new ApiRequestError("unknown_error", "Request failed.", response.status);
  }
}

/** Issues an authenticated `/api/*` request and parses the JSON response,
 * throwing an [`ApiRequestError`] for any non-2xx status. Every API module
 * in this directory builds its functions on top of this one helper. */
export async function requestJson<T>(
  fetcher: AuthenticatedFetch,
  path: string,
  init?: RequestInit,
): Promise<T> {
  const response = await fetcher(`${API_BASE_PATH}${path}`, {
    ...init,
    headers: { "Content-Type": "application/json", ...init?.headers },
  });
  if (!response.ok) {
    throw await toApiRequestError(response);
  }
  return (await response.json()) as T;
}

/** Same as [`requestJson`], for an endpoint that responds `204 No Content`
 * on success (currently only a hard `DELETE` — see
 * `db::recurring_charges::delete_planned`) — parsing a body here would
 * throw on the empty response. */
export async function requestNoContent(
  fetcher: AuthenticatedFetch,
  path: string,
  init?: RequestInit,
): Promise<void> {
  const response = await fetcher(`${API_BASE_PATH}${path}`, {
    ...init,
    headers: { "Content-Type": "application/json", ...init?.headers },
  });
  if (!response.ok) {
    throw await toApiRequestError(response);
  }
}
