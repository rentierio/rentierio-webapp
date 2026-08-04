import { useState } from "react";

import { Link, useRouterState } from "@tanstack/react-router";

import { APP_NAV_ITEMS } from "@/components/app/navItems";
import { CloseIcon, MenuIcon } from "@/components/ui/icons";
import { LogoMark } from "@/components/ui/LogoMark";
import { NavItem } from "@/components/ui/NavItem";

// Doubles as the "mobile application navigation" surface: below the `md`
// breakpoint the desktop sidebar is hidden, and this header's disclosure
// panel is the only way to reach other (mostly planned/disabled) sections.
export function AppHeader() {
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const pathname = useRouterState({ select: (state) => state.location.pathname });

  const [lastPathname, setLastPathname] = useState(pathname);
  if (pathname !== lastPathname) {
    setLastPathname(pathname);
    setIsMenuOpen(false);
  }

  return (
    <header className="border-b border-slate-200 bg-white">
      <div className="flex items-center justify-between px-4 py-3 sm:px-6 md:hidden">
        <Link to="/" className="flex items-center gap-2 text-base font-semibold text-slate-900">
          <LogoMark className="h-6 w-6" />
          Rentierio
        </Link>
        <button
          type="button"
          className="inline-flex items-center justify-center rounded-md p-2 text-slate-700 hover:bg-slate-100"
          aria-expanded={isMenuOpen}
          aria-controls="app-mobile-navigation"
          aria-label={isMenuOpen ? "Zavřít navigaci" : "Otevřít navigaci"}
          onClick={() => setIsMenuOpen((open) => !open)}
        >
          {isMenuOpen ? <CloseIcon /> : <MenuIcon />}
        </button>
      </div>

      <div className="hidden items-center px-6 py-3 md:flex">
        <p className="text-sm font-medium text-slate-500">Vývojová verze</p>
      </div>

      <nav
        id="app-mobile-navigation"
        aria-label="Navigace aplikace"
        hidden={!isMenuOpen}
        className="flex flex-col gap-1 border-t border-slate-200 px-4 py-3 md:hidden"
      >
        {APP_NAV_ITEMS.map((item) => (
          <NavItem key={item.label} {...item} />
        ))}
      </nav>
    </header>
  );
}
