import type { AuthenticatedFetch } from "@/api/http";
import { ApiRequestError, requestJson } from "@/api/http";

export type { ApiFieldError } from "@/api/http";
export { ApiRequestError };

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

export interface CurrentTenantSummary {
  contractId: string;
  firstName: string;
  lastName: string;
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
  /**
   * Only ever populated on units returned from a property-detail response
   * (`fetchPropertyDetail`, and the property mutation endpoints that return
   * `PropertyDetail`) — endpoints that return a bare `UnitSummary`
   * (`fetchUnit`, `createUnit`, `updateUnit`, `archiveUnit`) always send
   * `null` here since they have no occasion to compute it.
   */
  currentTenant: CurrentTenantSummary | null;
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
