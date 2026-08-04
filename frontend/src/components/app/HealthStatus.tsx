import { useHealthQuery } from "@/api/useHealthQuery";
import { StatusBadge } from "@/components/ui/StatusBadge";

// User-facing status only ever distinguishes checking / available /
// unavailable — never the raw fetch error, a stack trace, or backend
// internals. Reflects GET /health (liveness), not /ready: ordinary users
// should not see PostgreSQL readiness.
export function HealthStatus() {
  const healthQuery = useHealthQuery();

  return (
    <div className="flex items-center gap-2 text-sm text-slate-600">
      <span>Kontrola spojení:</span>
      {healthQuery.isPending ? (
        <StatusBadge tone="neutral">Kontroluje se…</StatusBadge>
      ) : healthQuery.isError ? (
        <StatusBadge tone="negative">API není dostupné</StatusBadge>
      ) : (
        <StatusBadge tone="positive">API je dostupné</StatusBadge>
      )}
    </div>
  );
}
