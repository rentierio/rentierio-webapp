import { API_BASE_PATH } from "@/api/config";

export interface HealthResponse {
  status: string;
}

// A focused type guard for this one small payload shape — not worth a
// runtime validation library for a single `{ status: string }` response.
function isHealthResponse(value: unknown): value is HealthResponse {
  return (
    typeof value === "object" &&
    value !== null &&
    "status" in value &&
    typeof (value as { status: unknown }).status === "string"
  );
}

// Generous enough for a local/LAN request, but short enough that the
// dashboard's status indicator never hangs indefinitely on a stalled
// connection.
const HEALTH_CHECK_TIMEOUT_MS = 5000;

export async function fetchHealth(signal?: AbortSignal): Promise<HealthResponse> {
  const controller = new AbortController();
  const timeoutId = setTimeout(() => controller.abort(), HEALTH_CHECK_TIMEOUT_MS);

  // An AbortSignal that is already aborted never fires a future "abort"
  // event, so it must be checked synchronously rather than only listened
  // for — otherwise a query cancelled before this function even runs would
  // never propagate the cancellation to our own controller.
  if (signal?.aborted) {
    controller.abort();
  } else {
    signal?.addEventListener("abort", () => controller.abort());
  }

  try {
    const response = await fetch(`${API_BASE_PATH}/health`, {
      signal: controller.signal,
    });
    if (!response.ok) {
      throw new Error(`unexpected health response status ${response.status}`);
    }

    const body: unknown = await response.json();
    if (!isHealthResponse(body) || body.status !== "ok") {
      throw new Error("unexpected health response body");
    }

    return body;
  } finally {
    clearTimeout(timeoutId);
  }
}
