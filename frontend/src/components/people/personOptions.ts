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

/** "+N další/dalších jednotku/jednotky/jednotek" — the people list's hint
 * that a person occupies more units than the single one shown on their
 * card (see `additionalCurrentUnitsCount`). Callers must only render this
 * for `count > 0`. */
export function additionalCurrentUnitsPhrase(count: number): string {
  if (count === 1) {
    return "+1 další jednotku";
  }
  if (count >= 2 && count <= 4) {
    return `+${count} další jednotky`;
  }
  return `+${count} dalších jednotek`;
}
