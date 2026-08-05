import type { PersonStatus } from "@/api/people";
import type { StatusTone } from "@/components/ui/StatusBadge";

export const PERSON_STATUS_LABELS: Record<PersonStatus, string> = {
  active: "Aktivní",
  archived: "Archivováno",
};

export const PERSON_STATUS_TONES: Record<PersonStatus, StatusTone> = {
  active: "positive",
  archived: "neutral",
};

/** Mirrors `domain::person::display_name` — kept in sync manually since
 * this is presentation-only, never the source of truth. */
export function personDisplayName(person: { firstName: string; lastName: string }): string {
  return `${person.firstName} ${person.lastName}`;
}
