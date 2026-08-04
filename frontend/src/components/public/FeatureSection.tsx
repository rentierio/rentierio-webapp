import { Card } from "@/components/ui/Card";
import { StatusBadge } from "@/components/ui/StatusBadge";

const PLANNED_FEATURES = [
  {
    title: "Nemovitosti a bytové jednotky",
    description:
      "Evidence budov a jednotlivých bytů, které správce pronajímá.",
  },
  {
    title: "Nájemníci a smlouvy",
    description:
      "Přehled nájemníků a jejich aktuálních i minulých nájemních smluv.",
  },
  {
    title: "Platby nájmu",
    description: "Záznam plateb nájmu a přehled, kdo má a nemá uhrazeno.",
  },
  {
    title: "Odečty měřidel",
    description: "Evidence odečtů vody, elektřiny a tepla v čase.",
  },
  {
    title: "Roční vyúčtování",
    description:
      "Vyúčtování záloh na služby oproti skutečným nákladům za rok.",
  },
  {
    title: "Dokumenty",
    description:
      "Smlouvy, dodatky a další dokumenty přiřazené k nemovitosti či nájemníkovi.",
  },
] as const;

export function FeatureSection() {
  return (
    <section id="funkce" className="mx-auto max-w-6xl px-4 py-16 sm:px-6">
      <h2 className="text-2xl font-semibold tracking-tight text-slate-900">
        Plánované funkce
      </h2>
      <p className="mt-2 max-w-2xl text-sm text-slate-600">
        Následující oblasti jsou v plánu vývoje. Jde zatím pouze o
        informativní přehled — nejde o funkční moduly ani o reálná data.
      </p>
      <div className="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {PLANNED_FEATURES.map((feature) => (
          <Card key={feature.title}>
            <div className="flex items-start justify-between gap-2">
              <h3 className="text-base font-semibold text-slate-900">
                {feature.title}
              </h3>
              <StatusBadge tone="neutral">Plánováno</StatusBadge>
            </div>
            <p className="mt-2 text-sm text-slate-600">{feature.description}</p>
          </Card>
        ))}
      </div>
    </section>
  );
}
