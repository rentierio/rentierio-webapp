import { Link } from "@tanstack/react-router";

import type { PartySummary } from "@/api/rentalContracts";
import { Card } from "@/components/ui/Card";
import { StatusBadge } from "@/components/ui/StatusBadge";

function PartyRow({ party }: { party: PartySummary }) {
  return (
    <>
      <Link
        to="/app/people/$personId"
        params={{ personId: party.personId }}
        className="font-medium text-brand-700 hover:underline"
      >
        {party.firstName} {party.lastName}
      </Link>
      <div className="flex items-center gap-2">
        {party.isPrimaryContact ? <StatusBadge tone="positive">Hlavní kontakt</StatusBadge> : null}
        {party.personStatus !== "active" ? <StatusBadge tone="neutral">Archivováno</StatusBadge> : null}
      </div>
    </>
  );
}

/** The tenant list shared by the Nájemníci tab and the Přehled tab's own
 * Nájemníci card — same content (person link + badges) in both places, per
 * the design handoff's own note that the Přehled version is "unchanged
 * content ... now inside a card with a header row." The two spots render
 * it differently, though: the tab's own page has no other chrome around
 * each row, so `"standalone"` (the default) keeps each party in its own
 * `Card` the way this list looked before the redesign; `"compact"` renders
 * a plain row instead, for when the list is already inside another card
 * (the Přehled Nájemníci card) — nesting a bordered `Card` inside another
 * `Card`'s own padding is not what the design calls for there. */
export function ContractPartiesList({
  parties,
  variant = "standalone",
}: {
  parties: PartySummary[];
  variant?: "standalone" | "compact";
}) {
  if (variant === "compact") {
    return (
      <ul className="flex flex-col">
        {parties.map((party) => (
          <li
            key={party.personId}
            className="flex items-center justify-between gap-3 border-b border-slate-100 py-3 last:border-0 last:pb-0 first:pt-0"
          >
            <PartyRow party={party} />
          </li>
        ))}
      </ul>
    );
  }

  return (
    <ul className="flex flex-col gap-3">
      {parties.map((party) => (
        <li key={party.personId}>
          <Card className="flex items-center justify-between gap-3">
            <PartyRow party={party} />
          </Card>
        </li>
      ))}
    </ul>
  );
}
