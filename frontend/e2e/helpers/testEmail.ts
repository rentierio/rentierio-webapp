import { randomUUID } from "node:crypto";

const DOMAIN = "@example.test";
const UUID_LENGTH = 36;
const SEPARATOR_LENGTH = 1;
// RFC 5321 caps the local-part (everything before "@") at 64 characters,
// and lettre enforces this strictly when building the outgoing message —
// a too-long prefix here doesn't fail loudly, the request still returns
// its generic 202 response, but the email silently never sends. (Found
// via a dashboard screenshot test whose 65-character local-part hung
// waiting for an email that was never dispatched.)
const MAX_LOCAL_PART_LENGTH = 64;
const MAX_PREFIX_LENGTH = MAX_LOCAL_PART_LENGTH - UUID_LENGTH - SEPARATOR_LENGTH;

/**
 * Builds a unique, never-reused test email address of the form
 * `<prefix>-<uuid>@example.test`, guarding against a too-long prefix
 * silently producing an undeliverable address.
 */
export function uniqueTestEmail(prefix: string): string {
  if (prefix.length > MAX_PREFIX_LENGTH) {
    throw new Error(
      `Test email prefix "${prefix}" is ${prefix.length} characters — the local part ` +
        `("prefix-<uuid>${DOMAIN}") must stay within RFC 5321's 64-character limit, so ` +
        `prefixes must be at most ${MAX_PREFIX_LENGTH} characters.`,
    );
  }
  return `${prefix}-${randomUUID()}${DOMAIN}`;
}
