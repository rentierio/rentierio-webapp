import { Link, type LinkProps } from "@tanstack/react-router";

interface LinkedTab {
  label: string;
  to: LinkProps["to"];
  params: LinkProps["params"];
  count?: number;
  planned?: false;
}

interface PlannedTab {
  label: string;
  planned: true;
}

export type ContractTab = LinkedTab | PlannedTab;

// Mirrors `NavItem`'s `data-[status=active]` active-styling trick (not
// `activeProps.className` — see that component's own doc comment for why
// Tailwind's generated stylesheet order defeats it) rather than introducing
// a second way to style an active router link in this codebase.
export function ContractTabBar({ tabs }: { tabs: ContractTab[] }) {
  return (
    // A real landmark, not a bare `div`: the main sidebar nav also has a
    // "Přehled" entry, and a contract's own "Nájemníci" tab shares its
    // label with the main "Nájemníci" nav item too — `aria-label` here is
    // both a genuine accessibility improvement and what scopes those
    // otherwise-ambiguous queries in tests.
    <nav aria-label="Záložky smlouvy" className="flex gap-1 overflow-x-auto px-6">
      {tabs.map((tab) =>
        tab.planned ? (
          <span
            key={tab.label}
            className="whitespace-nowrap border-b-2 border-transparent px-3.5 py-3 text-sm font-normal text-slate-400"
          >
            {tab.label}
          </span>
        ) : (
          <Link
            key={tab.label}
            to={tab.to}
            params={tab.params}
            className="whitespace-nowrap border-b-2 border-transparent px-3.5 py-3 text-sm font-medium text-slate-700 data-[status=active]:!border-brand-600 data-[status=active]:!font-semibold data-[status=active]:!text-brand-700"
            activeOptions={{ exact: true }}
          >
            {tab.label}
            {/* A zero count renders no badge at all — an empty section
                needs no "0" hint, and it keeps this tab's accessible name
                exactly its label instead of a run-on "Poplatky0" once the
                count loads (nothing separates the two text nodes in the
                computed name). */}
            {tab.count ? <span className="ml-1.5 text-slate-400">{tab.count}</span> : null}
          </Link>
        ),
      )}
    </nav>
  );
}
