import type { ComponentProps } from "react";

import { NavItem } from "@/components/ui/NavItem";

type NavItemData = ComponentProps<typeof NavItem>;

// "Přehled", "Nemovitosti", "Nájemníci", and "Smlouvy" are real routes. The
// rest are named here so future phases can wire them up one at a time
// without redesigning the navigation — see CLAUDE.md/roadmap.md for the
// planned build-out order.
export const APP_NAV_ITEMS: NavItemData[] = [
  { label: "Přehled", to: "/app" },
  { label: "Nemovitosti", to: "/app/properties" },
  { label: "Nájemníci", to: "/app/people" },
  { label: "Smlouvy", to: "/app/contracts" },
  { label: "Platby", planned: true },
  { label: "Odečty měřidel", planned: true },
  { label: "Vyúčtování", planned: true },
  { label: "Dokumenty", planned: true },
];
