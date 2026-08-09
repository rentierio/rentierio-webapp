import { useEffect } from "react";

import { useNavigate, useParams } from "@tanstack/react-router";

/**
 * `/app/properties/:propertyId/units/new` no longer has its own page —
 * adding a unit is now `UnitEditDialog`, opened over `PropertyDetailPage`
 * via `?addUnit=1` (see `router.tsx`). This route is kept only so an old
 * bookmark or external link still lands somewhere useful.
 */
export function AddUnitPage() {
  const { propertyId } = useParams({ from: "/app/properties/$propertyId/units/new" });
  const navigate = useNavigate();

  useEffect(() => {
    void navigate({
      to: "/app/properties/$propertyId",
      params: { propertyId },
      search: { addUnit: true },
      replace: true,
    });
  }, [navigate, propertyId]);

  return <p className="text-sm text-slate-500">Přesměrováváme…</p>;
}
