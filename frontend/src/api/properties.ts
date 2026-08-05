import { API_BASE_PATH } from "@/api/config";
import type { AuthContextValue } from "@/auth/AuthContext";

/** Matches the signature of `useAuth().authenticatedFetch` — every call in
 * this file needs it so a 401 transparently attempts one refresh-and-retry
 * (see AuthContext's doc comment); this module never calls the bare
 * `fetch` itself. */
type AuthenticatedFetch = AuthContextValue["authenticatedFetch"];

export type PropertyStatus = "active" | "archived";
export type UnitStatus = "active" | "archived";
export type UnitType = "apartment" | "house" | "room" | "garage" | "commercial" | "other";

export interface PropertySummary {
  id: string;
  name: string;
  formattedAddress: string;
  activeUnitCount: number;
  status: PropertyStatus;
}

export interface UnitSummary {
  id: string;
  propertyId: string;
  name: string;
  unitNumber: string | null;
  unitType: UnitType;
  floorNumber: number | null;
  floorLabel: string | null;
  disposition: string | null;
  areaM2: number | null;
  note: string | null;
  status: UnitStatus;
  createdAt: string;
  updatedAt: string;
}

export interface PropertyDetail {
  id: string;
  name: string;
  street: string;
  houseNumber: string;
  addressLine2: string | null;
  city: string;
  postalCode: string;
  countryCode: string;
  note: string | null;
  status: PropertyStatus;
  formattedAddress: string;
  createdAt: string;
  updatedAt: string;
  units: UnitSummary[];
  archivedUnitCount: number;
}

export interface PropertyInput {
  name: string;
  street: string;
  houseNumber: string;
  addressLine2: string | null;
  city: string;
  postalCode: string;
  countryCode: string;
  note: string | null;
}

export interface UnitInput {
  name: string;
  unitNumber: string | null;
  unitType: UnitType;
  floorNumber: number | null;
  floorLabel: string | null;
  disposition: string | null;
  areaM2: number | null;
  note: string | null;
}

export interface ApiFieldError {
  field: string;
  code: string;
  message: string;
}

/** Thrown by every function in this file when the backend responds with a
 * non-2xx status. `code` is the stable machine-readable error code (see
 * `crates/api/src/error.rs`) — callers should switch on it rather than
 * pattern-match `message`, which is English and meant for logs, not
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

async function requestJson<T>(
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

export const propertyKeys = {
  all: ["properties"] as const,
  lists: () => [...propertyKeys.all, "list"] as const,
  detail: (propertyId: string) => [...propertyKeys.all, "detail", propertyId] as const,
};

export const unitKeys = {
  all: ["units"] as const,
  detail: (unitId: string) => [...unitKeys.all, "detail", unitId] as const,
};

export function fetchProperties(
  fetcher: AuthenticatedFetch,
  signal?: AbortSignal,
): Promise<{ properties: PropertySummary[] }> {
  return requestJson(fetcher, "/properties", { signal });
}

export function fetchPropertyDetail(
  fetcher: AuthenticatedFetch,
  propertyId: string,
  signal?: AbortSignal,
): Promise<PropertyDetail> {
  return requestJson(fetcher, `/properties/${propertyId}`, { signal });
}

export function createProperty(
  fetcher: AuthenticatedFetch,
  property: PropertyInput,
  units: UnitInput[],
): Promise<PropertyDetail> {
  return requestJson(fetcher, "/properties", {
    method: "POST",
    body: JSON.stringify({ property, units }),
  });
}

export function updateProperty(
  fetcher: AuthenticatedFetch,
  propertyId: string,
  property: PropertyInput,
): Promise<PropertyDetail> {
  return requestJson(fetcher, `/properties/${propertyId}`, {
    method: "PATCH",
    body: JSON.stringify(property),
  });
}

export function archiveProperty(
  fetcher: AuthenticatedFetch,
  propertyId: string,
  cascadeArchiveUnits: boolean,
): Promise<PropertyDetail> {
  return requestJson(fetcher, `/properties/${propertyId}/archive`, {
    method: "POST",
    body: JSON.stringify({ cascadeArchiveUnits }),
  });
}

export function createUnit(
  fetcher: AuthenticatedFetch,
  propertyId: string,
  unit: UnitInput,
): Promise<UnitSummary> {
  return requestJson(fetcher, `/properties/${propertyId}/units`, {
    method: "POST",
    body: JSON.stringify(unit),
  });
}

export function fetchUnit(
  fetcher: AuthenticatedFetch,
  unitId: string,
  signal?: AbortSignal,
): Promise<UnitSummary> {
  return requestJson(fetcher, `/units/${unitId}`, { signal });
}

export function updateUnit(
  fetcher: AuthenticatedFetch,
  unitId: string,
  unit: UnitInput,
): Promise<UnitSummary> {
  return requestJson(fetcher, `/units/${unitId}`, {
    method: "PATCH",
    body: JSON.stringify(unit),
  });
}

export function archiveUnit(fetcher: AuthenticatedFetch, unitId: string): Promise<UnitSummary> {
  return requestJson(fetcher, `/units/${unitId}/archive`, { method: "POST" });
}
