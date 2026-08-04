import { useState } from "react";

import { Link, useRouterState } from "@tanstack/react-router";

import { buttonClasses } from "@/components/ui/buttonVariants";
import { cn } from "@/lib/cn";

const IN_PAGE_LINKS = [
  { label: "Funkce", href: "#funkce" },
  { label: "Stav projektu", href: "#stav" },
];

export function PublicHeader() {
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const pathname = useRouterState({ select: (state) => state.location.pathname });

  // Belt-and-suspenders: closes the menu on any route change, not just the
  // explicit onClick handlers below (e.g. browser back/forward). Adjusting
  // state during render (rather than in an effect) is the React-recommended
  // way to reset state in response to a prop/derived-value change.
  const [lastPathname, setLastPathname] = useState(pathname);
  if (pathname !== lastPathname) {
    setLastPathname(pathname);
    setIsMenuOpen(false);
  }

  const closeMenu = () => setIsMenuOpen(false);

  return (
    <header className="border-b border-slate-200 bg-white">
      <div className="mx-auto flex max-w-6xl items-center justify-between px-4 py-4 sm:px-6">
        <Link to="/" className="text-lg font-semibold text-slate-900">
          Rentierio
        </Link>

        <nav aria-label="Hlavní navigace" className="hidden items-center gap-6 md:flex">
          {IN_PAGE_LINKS.map((link) => (
            <a
              key={link.href}
              href={link.href}
              className="text-sm font-medium text-slate-600 hover:text-slate-900"
            >
              {link.label}
            </a>
          ))}
        </nav>

        <div className="hidden items-center gap-3 md:flex">
          <Link to="/login" className={buttonClasses("ghost")}>
            Přihlásit se
          </Link>
          <Link to="/register" className={buttonClasses("primary")}>
            Požádat o testovací přístup
          </Link>
        </div>

        <button
          type="button"
          className="inline-flex items-center justify-center rounded-md p-2 text-slate-700 hover:bg-slate-100 md:hidden"
          aria-expanded={isMenuOpen}
          aria-controls="mobile-navigation"
          aria-label={isMenuOpen ? "Zavřít navigaci" : "Otevřít navigaci"}
          onClick={() => setIsMenuOpen((open) => !open)}
        >
          {isMenuOpen ? <CloseIcon /> : <MenuIcon />}
        </button>
      </div>

      {isMenuOpen ? (
        <nav
          id="mobile-navigation"
          aria-label="Mobilní navigace"
          className="border-t border-slate-200 px-4 pb-4 md:hidden"
        >
          <div className="flex flex-col gap-3 pt-3">
            {IN_PAGE_LINKS.map((link) => (
              <a
                key={link.href}
                href={link.href}
                className="text-sm font-medium text-slate-700"
                onClick={closeMenu}
              >
                {link.label}
              </a>
            ))}
            <Link
              to="/login"
              className={cn(buttonClasses("secondary"), "w-full")}
              onClick={closeMenu}
            >
              Přihlásit se
            </Link>
            <Link
              to="/register"
              className={cn(buttonClasses("primary"), "w-full")}
              onClick={closeMenu}
            >
              Požádat o testovací přístup
            </Link>
          </div>
        </nav>
      ) : null}
    </header>
  );
}

function MenuIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      className="h-6 w-6"
      aria-hidden="true"
    >
      <path
        strokeLinecap="round"
        strokeLinejoin="round"
        d="M3.75 6.75h16.5M3.75 12h16.5M3.75 17.25h16.5"
      />
    </svg>
  );
}

function CloseIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      className="h-6 w-6"
      aria-hidden="true"
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M6 18L18 6M6 6l12 12" />
    </svg>
  );
}
