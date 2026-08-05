import type { AuthenticatedFetch } from "@/api/http";
import { requestJson } from "@/api/http";
import type { ContractSummary } from "@/api/rentalContracts";

export type PersonStatus = "active" | "archived";
export type PersonListFilter = "active" | "archived" | "all";

export interface PersonAddress {
  street: string;
  houseNumber: string;
  addressLine2: string | null;
  city: string;
  postalCode: string;
  countryCode: string;
}

export interface PersonSummary {
  id: string;
  firstName: string;
  lastName: string;
  email: string | null;
  phone: string | null;
  status: PersonStatus;
  currentPropertyName: string | null;
  currentUnitName: string | null;
  /** How many *other* units this person currently occupies beyond
   * `currentPropertyName`/`currentUnitName` (e.g. an apartment and a
   * separately rented garage) — `0` when there is zero or one. */
  additionalCurrentUnitsCount: number;
}

export interface PersonDetail {
  id: string;
  firstName: string;
  lastName: string;
  email: string | null;
  phone: string | null;
  dateOfBirth: string | null;
  address: PersonAddress | null;
  note: string | null;
  status: PersonStatus;
  createdAt: string;
  updatedAt: string;
  contracts: ContractSummary[];
}

export interface PersonInput {
  firstName: string;
  lastName: string;
  email: string | null;
  phone: string | null;
  dateOfBirth: string | null;
  address: PersonAddress | null;
  note: string | null;
}

export const personKeys = {
  all: ["people"] as const,
  lists: () => [...personKeys.all, "list"] as const,
  list: (filter: PersonListFilter) => [...personKeys.lists(), filter] as const,
  detail: (personId: string) => [...personKeys.all, "detail", personId] as const,
};

export function fetchPeople(
  fetcher: AuthenticatedFetch,
  filter: PersonListFilter,
  signal?: AbortSignal,
): Promise<{ people: PersonSummary[] }> {
  return requestJson(fetcher, `/people?status=${filter}`, { signal });
}

export function fetchPersonDetail(
  fetcher: AuthenticatedFetch,
  personId: string,
  signal?: AbortSignal,
): Promise<PersonDetail> {
  return requestJson(fetcher, `/people/${personId}`, { signal });
}

export function createPerson(
  fetcher: AuthenticatedFetch,
  person: PersonInput,
): Promise<PersonDetail> {
  return requestJson(fetcher, "/people", {
    method: "POST",
    body: JSON.stringify(person),
  });
}

export function updatePerson(
  fetcher: AuthenticatedFetch,
  personId: string,
  person: PersonInput,
): Promise<PersonDetail> {
  return requestJson(fetcher, `/people/${personId}`, {
    method: "PATCH",
    body: JSON.stringify(person),
  });
}

export function archivePerson(fetcher: AuthenticatedFetch, personId: string): Promise<PersonDetail> {
  return requestJson(fetcher, `/people/${personId}/archive`, { method: "POST" });
}
