import { z } from "zod";

// Frontend validation improves usability (immediate feedback, no round
// trip) but never replaces the backend's authoritative validation in
// crates/domain/src/person.rs — lengths/ranges here are a best-effort
// mirror, not the source of truth.

const FIRST_NAME_MAX_LEN = 100;
const LAST_NAME_MAX_LEN = 100;
const PHONE_MAX_LEN = 30;
const PHONE_MIN_DIGITS = 4;
const STREET_MAX_LEN = 200;
const HOUSE_NUMBER_MAX_LEN = 20;
const ADDRESS_LINE_2_MAX_LEN = 200;
const CITY_MAX_LEN = 100;
const POSTAL_CODE_MAX_LEN = 20;
const NOTE_MAX_LEN = 2000;
const MAX_AGE_YEARS = 130;

const optionalEmailString = z
  .string()
  .max(320, "E-mail je příliš dlouhý.")
  .refine(
    (value) => value.trim() === "" || /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value.trim()),
    "Zadejte platnou e-mailovou adresu.",
  );

const optionalPhoneString = z
  .string()
  .max(PHONE_MAX_LEN, `Telefon může mít nejvýše ${PHONE_MAX_LEN} znaků.`)
  .refine((value) => {
    const trimmed = value.trim();
    if (trimmed === "") {
      return true;
    }
    const digitCount = (trimmed.match(/\d/g) ?? []).length;
    const onlyAcceptedChars = /^[\d +()-]+$/.test(trimmed);
    return digitCount >= PHONE_MIN_DIGITS && onlyAcceptedChars;
  }, "Zadejte platné telefonní číslo (číslice, mezery, '+', '-', '(', ')').");

const optionalDateOfBirthString = z.string().refine((value) => {
  if (value.trim() === "") {
    return true;
  }
  const date = new Date(`${value}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) {
    return false;
  }
  const today = new Date();
  if (date.getTime() > today.getTime()) {
    return false;
  }
  const earliest = new Date(today);
  earliest.setUTCFullYear(earliest.getUTCFullYear() - MAX_AGE_YEARS);
  return date.getTime() >= earliest.getTime();
}, `Zadejte platné datum narození (ne v budoucnosti, ne starší než ${MAX_AGE_YEARS} let).`);

export const personDraftSchema = z
  .object({
    firstName: z
      .string()
      .trim()
      .min(1, "Zadejte jméno.")
      .max(FIRST_NAME_MAX_LEN, `Jméno může mít nejvýše ${FIRST_NAME_MAX_LEN} znaků.`),
    lastName: z
      .string()
      .trim()
      .min(1, "Zadejte příjmení.")
      .max(LAST_NAME_MAX_LEN, `Příjmení může mít nejvýše ${LAST_NAME_MAX_LEN} znaků.`),
    email: optionalEmailString,
    phone: optionalPhoneString,
    dateOfBirth: optionalDateOfBirthString,
    street: z.string().max(STREET_MAX_LEN, `Ulice může mít nejvýše ${STREET_MAX_LEN} znaků.`),
    houseNumber: z
      .string()
      .max(HOUSE_NUMBER_MAX_LEN, `Číslo popisné může mít nejvýše ${HOUSE_NUMBER_MAX_LEN} znaků.`),
    addressLine2: z
      .string()
      .max(ADDRESS_LINE_2_MAX_LEN, `Doplňující adresa může mít nejvýše ${ADDRESS_LINE_2_MAX_LEN} znaků.`),
    city: z.string().max(CITY_MAX_LEN, `Město může mít nejvýše ${CITY_MAX_LEN} znaků.`),
    postalCode: z
      .string()
      .max(POSTAL_CODE_MAX_LEN, `PSČ může mít nejvýše ${POSTAL_CODE_MAX_LEN} znaků.`),
    countryCode: z.string(),
    note: z.string().max(NOTE_MAX_LEN, `Poznámka může mít nejvýše ${NOTE_MAX_LEN} znaků.`),
  })
  // Mirrors domain::person::push_address's "complete minimum address" rule:
  // once the user has entered any address field, street/houseNumber/city/
  // postalCode become required together (addressLine2 stays optional).
  .superRefine((values, ctx) => {
    // Mirrors personModel.ts's `hasAddressContent`: a country code changed
    // away from the default also counts as "the user started entering an
    // address" — otherwise typing only a non-CZ country code would pass
    // this check but still get sent as an incomplete address, surfacing
    // only as an unmapped backend validation error with no field
    // highlighted (see AddPersonPage.tsx's generic fallback message).
    const countryChangedFromDefault =
      values.countryCode.trim() !== "" && values.countryCode.trim().toUpperCase() !== "CZ";
    const hasAnyAddressField =
      values.street.trim() !== "" ||
      values.houseNumber.trim() !== "" ||
      values.addressLine2.trim() !== "" ||
      values.city.trim() !== "" ||
      values.postalCode.trim() !== "" ||
      countryChangedFromDefault;
    if (!hasAnyAddressField) {
      return;
    }
    if (values.street.trim() === "") {
      ctx.addIssue({ code: "custom", path: ["street"], message: "Zadejte ulici." });
    }
    if (values.houseNumber.trim() === "") {
      ctx.addIssue({ code: "custom", path: ["houseNumber"], message: "Zadejte číslo popisné." });
    }
    if (values.city.trim() === "") {
      ctx.addIssue({ code: "custom", path: ["city"], message: "Zadejte město." });
    }
    if (values.postalCode.trim() === "") {
      ctx.addIssue({ code: "custom", path: ["postalCode"], message: "Zadejte PSČ." });
    }
  });
