import type { ComponentProps } from "react";

import type { LinkProps } from "@tanstack/react-router";

import { NavItem } from "@/components/ui/NavItem";

type NavItemData = ComponentProps<typeof NavItem>;

export interface NavGroup {
  /** Omitted for the leading, ungrouped "Přehled" entry. */
  label?: string;
  items: NavItemData[];
}

export const APP_PRIMARY_ACTION: { label: string; to: LinkProps["to"] } = {
  label: "+ Nový nájem",
  to: "/app/contracts/new",
};

// "Nemovitosti a jednotky", "Nájemníci", "Smlouvy", and "Platby" are real
// routes. The rest are named here so future phases can wire them up one at
// a time without redesigning the navigation — see CLAUDE.md/roadmap.md for
// the planned build-out order. Document *templates* stay here under Nastavení
// because a template belongs to the workspace, not to one contract — the
// per-contract document lifecycle itself is reached from a contract's own
// Dokumenty tab, not from this nav.
export const APP_NAV_GROUPS: NavGroup[] = [
  { items: [{ label: "Přehled", to: "/app" }] },
  {
    label: "Majetek",
    items: [
      { label: "Nemovitosti a jednotky", to: "/app/properties" },
      { label: "Měřidla a odečty", planned: true },
    ],
  },
  {
    label: "Nájmy",
    items: [
      { label: "Smlouvy", to: "/app/contracts" },
      { label: "Nájemníci", to: "/app/people" },
    ],
  },
  {
    label: "Peníze",
    items: [
      { label: "Platby", to: "/app/platby" },
      { label: "Bankovní výpisy", to: "/app/bankovni-vypisy" },
      { label: "Vyúčtování", planned: true },
    ],
  },
  {
    label: "Nastavení",
    items: [{ label: "Šablony dokumentů", planned: true }],
  },
];
