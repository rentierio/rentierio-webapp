import { useEffect } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import { useUnit } from "@/api/useUnit";
import { Alert } from "@/components/ui/Alert";

/**
 * `/app/units/:unitId/edit` no longer has its own page — editing a unit is
 * now `UnitEditDialog`, opened over `PropertyDetailPage` via `?editUnit=`
 * (see `router.tsx`). This route is kept only so an old bookmark or
 * external link still lands somewhere useful: it looks up the unit's
 * property (not present in this URL) and redirects to the new location.
 */
export function EditUnitPage() {
  const { unitId } = useParams({ from: "/app/units/$unitId/edit" });
  const navigate = useNavigate();
  const unitQuery = useUnit(unitId);

  useEffect(() => {
    if (unitQuery.data) {
      void navigate({
        to: "/app/properties/$propertyId",
        params: { propertyId: unitQuery.data.propertyId },
        search: { editUnit: unitId },
        replace: true,
      });
    }
  }, [navigate, unitId, unitQuery.data]);

  if (unitQuery.isError) {
    return (
      <Alert tone="warning" title="Tato jednotka nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  return <p className="text-sm text-slate-500">Načítáme jednotku…</p>;
}
