import { Link } from "@tanstack/react-router";

import { useProperties } from "@/api/useProperties";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";

function pluralizeProperties(count: number): string {
  if (count === 1) {
    return "1 nemovitost";
  }
  if (count >= 2 && count <= 4) {
    return `${count} nemovitosti`;
  }
  return `${count} nemovitostí`;
}

function pluralizeUnitsTotal(count: number): string {
  if (count === 1) {
    return "1 jednotka";
  }
  if (count >= 2 && count <= 4) {
    return `${count} jednotky`;
  }
  return `${count} jednotek`;
}

/** Same grammar as `pluralizeUnitsTotal`, but for a table cell where zero
 * reads better as "no units yet" than "0 jednotek". */
function unitCountCell(count: number): string {
  return count === 0 ? "Zatím bez jednotek" : pluralizeUnitsTotal(count);
}

export function PropertiesListPage() {
  const propertiesQuery = useProperties();

  const primaryAction = (
    <Link to="/app/properties/new" className={buttonClasses("primary")}>
      Přidat nemovitost
    </Link>
  );

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Nemovitosti a jednotky</h1>
          {!propertiesQuery.isPending && !propertiesQuery.isError ? (
            <p className="text-sm text-slate-600">
              {pluralizeProperties(propertiesQuery.data.properties.length)} ·{" "}
              {pluralizeUnitsTotal(
                propertiesQuery.data.properties.reduce((sum, property) => sum + property.activeUnitCount, 0),
              )}
            </p>
          ) : null}
        </div>
        {primaryAction}
      </div>

      {propertiesQuery.isPending ? (
        <p className="text-sm text-slate-500">Načítáme nemovitosti…</p>
      ) : propertiesQuery.isError ? (
        <Alert tone="warning" title="Nemovitosti se nepodařilo načíst.">
          <div className="flex items-center justify-between gap-4">
            <span>Zkuste to prosím znovu.</span>
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void propertiesQuery.refetch()}
            >
              Zkusit znovu
            </button>
          </div>
        </Alert>
      ) : propertiesQuery.data.properties.length === 0 ? (
        <EmptyState
          title="Zatím žádné nemovitosti"
          description="Založte první nemovitost a přidejte k ní rentabilní jednotky."
          action={
            <Link to="/app/properties/new" className={buttonClasses("primary")}>
              Založit první nemovitost
            </Link>
          }
        />
      ) : (
        // See ContractsListPage.tsx for why this is a plain `<div>` grid
        // rather than `<Card className="p-0">`: Tailwind's `.p-6`/`.p-0`
        // cascade-order footgun means the override wouldn't actually win.
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div className="min-w-[560px]">
              <div className="grid grid-cols-[1.4fr_1.4fr_160px] gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2.5 text-xs font-medium uppercase tracking-[0.04em] text-slate-500">
                <span>Nemovitost</span>
                <span>Adresa</span>
                <span className="text-right">Jednotky</span>
              </div>
              {propertiesQuery.data.properties.map((property) => (
                <Link
                  key={property.id}
                  to="/app/properties/$propertyId"
                  params={{ propertyId: property.id }}
                  className="grid grid-cols-[1.4fr_1.4fr_160px] gap-4 border-b border-slate-100 px-5 py-3 text-sm hover:bg-slate-50"
                >
                  <span className="flex items-center gap-2">
                    <span className="font-medium text-brand-700">{property.name}</span>
                    {property.status !== "active" ? (
                      <StatusBadge tone="neutral">Archivováno</StatusBadge>
                    ) : null}
                  </span>
                  <span className="self-center text-slate-700">{property.formattedAddress}</span>
                  <span className="self-center text-right text-slate-600">
                    {unitCountCell(property.activeUnitCount)}
                  </span>
                </Link>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
