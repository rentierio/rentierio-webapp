import { Link } from "@tanstack/react-router";

import type { PartySummary } from "@/api/rentalContracts";
import { Card } from "@/components/ui/Card";
import { StatusBadge } from "@/components/ui/StatusBadge";

/** The tenant list shared verbatim by the Nájemníci tab (its own page) and
 * the Přehled tab (inside a card with a header) — same content, per the
 * design handoff's own note that the Přehled version is "unchanged content
 * ... now inside a card with a header row." */
export function ContractPartiesList({ parties }: { parties: PartySummary[] }) {
  return (
    <ul className="flex flex-col gap-3">
      {parties.map((party) => (
        <li key={party.personId}>
          <Card className="flex items-center justify-between gap-3">
            <Link
              to="/app/people/$personId"
              params={{ personId: party.personId }}
              className="font-medium text-brand-700 hover:underline"
            >
              {party.firstName} {party.lastName}
            </Link>
            <div className="flex items-center gap-2">
              {party.isPrimaryContact ? <StatusBadge tone="positive">Hlavní kontakt</StatusBadge> : null}
              {party.personStatus !== "active" ? (
                <StatusBadge tone="neutral">Archivováno</StatusBadge>
              ) : null}
            </div>
          </Card>
        </li>
      ))}
    </ul>
  );
}
