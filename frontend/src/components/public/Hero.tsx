import { Link } from "@tanstack/react-router";

import { buttonClasses } from "@/components/ui/buttonVariants";
import { StatusBadge } from "@/components/ui/StatusBadge";

export function Hero() {
  return (
    <section className="mx-auto max-w-6xl px-4 py-16 sm:px-6 sm:py-24">
      <div className="flex flex-wrap gap-2">
        <StatusBadge tone="neutral">Soukromý testovací projekt</StatusBadge>
        <StatusBadge tone="warning">Ve vývoji</StatusBadge>
      </div>
      <h1 className="mt-6 max-w-2xl text-4xl font-semibold tracking-tight text-slate-900 sm:text-5xl">
        Správa pronájmů na jednom místě
      </h1>
      <p className="mt-4 max-w-2xl text-lg text-slate-600">
        Rentierio vzniká primárně pro správu vlastních pronajímaných bytů —
        evidenci nemovitostí, nájemníků, smluv, plateb, odečtů měřidel a
        ročních vyúčtování na jednom místě, místo tabulek a papírových
        záznamů.
      </p>
      <p className="mt-4 max-w-2xl text-sm text-slate-500">
        Projekt je v rané fázi testování a slouží zatím primárně pro správu
        malého počtu bytů a nájemníků. Funkce a datové struktury se mohou v
        průběhu vývoje měnit. Vybraní externí uživatelé budou moci později
        požádat o testovací přístup.
      </p>
      <div className="mt-8 flex flex-wrap gap-3">
        <Link to="/register" className={buttonClasses("primary")}>
          Požádat o testovací přístup
        </Link>
        <Link to="/login" className={buttonClasses("secondary")}>
          Přihlásit se
        </Link>
      </div>
    </section>
  );
}
