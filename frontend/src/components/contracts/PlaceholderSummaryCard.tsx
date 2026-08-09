import { Link } from "@tanstack/react-router";

import { Card } from "@/components/ui/Card";

/** A generic quiet card for a Přehled section that has no real data behind
 * it yet (Dokumenty, Předání a klíče) — same visual pattern as
 * `DepositSummaryCard`, but static, since there is no query to run. Never
 * fabricates business data (e.g. a document count) to fill the space.
 *
 * `tab` is a closed union (not a generic `LinkProps["to"]`) so each branch
 * below is a route literal TanStack Router can pair with its own params
 * shape — a generic `to` prop combined with a separately-typed `params`
 * object doesn't type-check against the router's per-route params union. */
export function PlaceholderSummaryCard({
  title,
  subtitle,
  linkLabel,
  tab,
  contractId,
}: {
  title: string;
  subtitle: string;
  linkLabel: string;
  tab: "dokumenty" | "predani-a-klice";
  contractId: string;
}) {
  const link =
    tab === "dokumenty" ? (
      <Link
        to="/app/contracts/$contractId/dokumenty"
        params={{ contractId }}
        className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
      >
        {linkLabel}
      </Link>
    ) : (
      <Link
        to="/app/contracts/$contractId/predani-a-klice"
        params={{ contractId }}
        className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
      >
        {linkLabel}
      </Link>
    );

  return (
    <Card className="flex items-center justify-between gap-3 px-6 py-4">
      <div>
        <p className="text-sm font-medium text-slate-900">{title}</p>
        <p className="mt-0.5 text-[13px] text-slate-500">{subtitle}</p>
      </div>
      {link}
    </Card>
  );
}
