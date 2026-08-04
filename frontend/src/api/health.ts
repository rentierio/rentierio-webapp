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
  signal?.addEventListener("abort", () => controller.abort());

  try {
    const response = await fetch(`${API_BASE_PATH}/health`, {
      signal: controller.signal,
    });
    if (!response.ok) {
      throw new Error(`unexpected health response status ${response.status}`);
    }

    const body: unknown = await response.json();
    if (!isHealthResponse(body)) {
      throw new Error("unexpected health response shape");
    }

    return body;
  } finally {
    clearTimeout(timeoutId);
  }
}
