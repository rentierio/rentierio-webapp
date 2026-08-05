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

/** A person's full display name ("First Last"), used wherever a compact
 * human-readable label is needed (contract party lists, selectors). */
export function personDisplayName(person: { firstName: string; lastName: string }): string {
  return `${person.firstName} ${person.lastName}`;
}
