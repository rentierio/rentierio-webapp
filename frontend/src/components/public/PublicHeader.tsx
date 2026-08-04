import { useState } from "react";

import { Link, useRouterState } from "@tanstack/react-router";

import { buttonClasses } from "@/components/ui/buttonVariants";
import { CloseIcon, MenuIcon } from "@/components/ui/icons";
import { LogoMark } from "@/components/ui/LogoMark";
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

  // The #funkce/#stav anchors only exist on the landing page itself; on
  // every other page sharing this header (/login, /register, not-found)
  // they would be dead links pointing at nothing on the current page.
  const isOnLandingPage = pathname === "/";

  return (
    <header className="border-b border-slate-200 bg-white">
      <div className="mx-auto flex max-w-6xl items-center justify-between px-4 py-4 sm:px-6">
        <Link to="/" className="flex items-center gap-2 text-lg font-semibold text-slate-900">
          <LogoMark className="h-7 w-7" />
          Rentierio
        </Link>

        {isOnLandingPage ? (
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
        ) : null}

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

      {/* Always rendered (visibility toggled via the `hidden` attribute)
          rather than conditionally mounted, so `aria-controls` above always
          points at a real element instead of dangling while closed. */}
      <nav
        id="mobile-navigation"
        aria-label="Mobilní navigace"
        hidden={!isMenuOpen}
        className="border-t border-slate-200 px-4 pb-4 md:hidden"
      >
        <div className="flex flex-col gap-3 pt-3">
          {isOnLandingPage
            ? IN_PAGE_LINKS.map((link) => (
                <a
                  key={link.href}
                  href={link.href}
                  className="text-sm font-medium text-slate-700"
                  onClick={closeMenu}
                >
                  {link.label}
                </a>
              ))
            : null}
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
    </header>
  );
}
