import { Alert } from "@/components/ui/Alert";

export function ProjectStatusSection() {
  return (
    <section id="stav" className="mx-auto max-w-6xl px-4 py-16 sm:px-6">
      <h2 className="text-2xl font-semibold tracking-tight text-slate-900">
        Stav projektu
      </h2>
      <div className="mt-4 max-w-3xl">
        <Alert tone="info" title="Rané testování">
          Rentierio se aktuálně nachází v rané fázi testování a nejde o
          dokončenou komerční službu. Přihlašování ani registrace zatím
          nejsou aktivní — příslušné stránky slouží pouze jako náhled
          připravovaného rozhraní. Funkce a datové struktury se mohou v
          průběhu vývoje měnit.
        </Alert>
      </div>
    </section>
  );
}
