import type { PersonDetail, PersonInput } from "@/api/people";

/** A person being edited in a form. All fields are strings (even the date)
 * because they're bound directly to form inputs — converted to the typed
 * `PersonInput` shape only at submission time via `toPersonInput`. Mirrors
 * `UnitDraft`'s role for units (see wizard/wizardModel.ts). */
export interface PersonDraft {
  firstName: string;
  lastName: string;
  email: string;
  phone: string;
  dateOfBirth: string;
  street: string;
  houseNumber: string;
  addressLine2: string;
  city: string;
  postalCode: string;
  countryCode: string;
  note: string;
}

export const BLANK_PERSON_DRAFT: PersonDraft = {
  firstName: "",
  lastName: "",
  email: "",
  phone: "",
  dateOfBirth: "",
  street: "",
  houseNumber: "",
  addressLine2: "",
  city: "",
  postalCode: "",
  // Defaults to Czechia for this Czech-language application, same as the
  // property wizard's address step — not a database-level default.
  countryCode: "CZ",
  note: "",
};

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

export function toPersonDraft(person: PersonDetail): PersonDraft {
  return {
    firstName: person.firstName,
    lastName: person.lastName,
    email: person.email ?? "",
    phone: person.phone ?? "",
    dateOfBirth: person.dateOfBirth ?? "",
    street: person.address?.street ?? "",
    houseNumber: person.address?.houseNumber ?? "",
    addressLine2: person.address?.addressLine2 ?? "",
    city: person.address?.city ?? "",
    postalCode: person.address?.postalCode ?? "",
    countryCode: person.address?.countryCode ?? "CZ",
    note: person.note ?? "",
  };
}

/** Whether any address field carries real content. Mirrors the backend's
 * own "all blank normalizes to absent" rule (see
 * `domain::person::push_address`) — sending an all-blank address object
 * would be handled identically server-side, but building `null` here keeps
 * the request payload honest about what the user actually entered. */
function hasAddressContent(draft: PersonDraft): boolean {
  const countryChangedFromDefault =
    draft.countryCode.trim() !== "" && draft.countryCode.trim().toUpperCase() !== "CZ";
  return (
    draft.street.trim() !== "" ||
    draft.houseNumber.trim() !== "" ||
    draft.addressLine2.trim() !== "" ||
    draft.city.trim() !== "" ||
    draft.postalCode.trim() !== "" ||
    countryChangedFromDefault
  );
}

export function toPersonInput(draft: PersonDraft): PersonInput {
  return {
    firstName: draft.firstName.trim(),
    lastName: draft.lastName.trim(),
    email: blankToNull(draft.email),
    phone: blankToNull(draft.phone),
    dateOfBirth: blankToNull(draft.dateOfBirth),
    address: hasAddressContent(draft)
      ? {
          street: draft.street.trim(),
          houseNumber: draft.houseNumber.trim(),
          addressLine2: blankToNull(draft.addressLine2),
          city: draft.city.trim(),
          postalCode: draft.postalCode.trim(),
          countryCode: draft.countryCode.trim().toUpperCase(),
        }
      : null,
    note: blankToNull(draft.note),
  };
}
