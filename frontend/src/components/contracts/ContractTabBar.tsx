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
                needs no "0" hint. Any count that *does* show is
                `aria-hidden`: nothing separates the label and count text
                nodes in the computed accessible name (it would otherwise
                read "Poplatky5"/"Nájemníci1"), and — since this codebase's
                exact-name tab queries (`openContractTab` in the e2e specs)
                rely on a tab's name staying exactly its label — folding the
                count into the name at all would make every such query
                start failing the moment that tab's count becomes nonzero,
                the same failure class that broke the zero case before. */}
            {tab.count ? (
              <span aria-hidden="true" className="ml-1.5 text-slate-400">
                {tab.count}
              </span>
            ) : null}
          </Link>
        ),
      )}
    </nav>
  );
}
