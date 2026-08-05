import { Link } from "@tanstack/react-router";

import { useProperties } from "@/api/useProperties";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge } from "@/components/ui/StatusBadge";

export function PropertiesListPage() {
  const propertiesQuery = useProperties();

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title="Nemovitosti"
          description="Přehled nemovitostí ve vašem workspace a jejich aktivních jednotek."
        />
        <Link to="/app/properties/new" className={buttonClasses("primary")}>
          Přidat nemovitost
        </Link>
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
        <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {propertiesQuery.data.properties.map((property) => (
            <li key={property.id}>
              <Link
                to="/app/properties/$propertyId"
                params={{ propertyId: property.id }}
                className="block focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
              >
                <Card className="flex h-full flex-col gap-2 transition-shadow hover:shadow-md">
                  <div className="flex items-start justify-between gap-2">
                    <p className="font-semibold text-slate-900">{property.name}</p>
                    {property.status !== "active" ? (
                      <StatusBadge tone="neutral">Archivováno</StatusBadge>
                    ) : null}
                  </div>
                  <p className="text-sm text-slate-600">{property.formattedAddress}</p>
                  <p className="mt-auto text-sm text-slate-500">
                    {property.activeUnitCount === 0
                      ? "Zatím bez jednotek"
                      : `${property.activeUnitCount} ${unitCountWord(property.activeUnitCount)}`}
                  </p>
                </Card>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function unitCountWord(count: number): string {
  if (count === 1) {
    return "aktivní jednotka";
  }
  if (count >= 2 && count <= 4) {
    return "aktivní jednotky";
  }
  return "aktivních jednotek";
}
