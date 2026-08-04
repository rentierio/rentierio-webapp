import { HealthStatus } from "@/components/app/HealthStatus";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";

// Deliberately neutral placeholders, never fabricated counts — there is no
// property/tenant/contract/payment data model yet (see .agents/roadmap.md).
const PLACEHOLDER_CARDS = [
  { title: "Nemovitosti", value: "Zatím bez dat" },
  { title: "Aktivní smlouvy", value: "Zatím bez dat" },
  { title: "Nájemníci", value: "Zatím bez dat" },
  { title: "Splatnosti k úhradě", value: "Nenastaveno" },
] as const;

export function DashboardPage() {
  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title="Přehled"
          description="Základní přehled aplikace. Obchodní funkce (nemovitosti, nájemníci, smlouvy, platby) budou přidány v dalších fázích vývoje."
        />
        <HealthStatus />
      </div>

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {PLACEHOLDER_CARDS.map((card) => (
          <Card key={card.title}>
            <p className="text-sm text-slate-500">{card.title}</p>
            <p className="mt-2 text-2xl font-semibold text-slate-900">
              {card.value}
            </p>
          </Card>
        ))}
      </div>

      <EmptyState
        title="Zatím žádná data"
        description="Evidence nemovitostí, nájemníků a smluv bude přidána v následujících fázích vývoje."
      />
    </div>
  );
}
