import { useState } from "react";

import { Link, useNavigate, useRouterState } from "@tanstack/react-router";

import { AppNavGroups } from "@/components/app/AppNavGroups";
import { Button } from "@/components/ui/Button";
import { CloseIcon, MenuIcon } from "@/components/ui/icons";
import { LogoMark } from "@/components/ui/LogoMark";
import { useAuth } from "@/auth/useAuth";

const ROLE_LABELS: Record<string, string> = {
  owner: "Vlastník",
  member: "Člen",
};

function roleLabel(role: string): string {
  return ROLE_LABELS[role] ?? role;
}

// Doubles as the "mobile application navigation" surface: below the `md`
// breakpoint the desktop sidebar is hidden, and this header's disclosure
// panel is the only way to reach other (mostly planned/disabled) sections.
export function AppHeader() {
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const { user, workspace, logout } = useAuth();
  const navigate = useNavigate();

  const [lastPathname, setLastPathname] = useState(pathname);
  if (pathname !== lastPathname) {
    setLastPathname(pathname);
    setIsMenuOpen(false);
  }

  async function handleLogout() {
    await logout();
    void navigate({ to: "/login" });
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

      {/* h-16, matching AppSidebar's own logo block exactly — see its
          comment for why a shared fixed height (not matching padding
          alone) is what keeps the two border-b lines aligned. */}
      <div className="hidden h-16 items-center justify-between gap-4 px-6 md:flex">
        <p className="text-sm font-medium text-slate-500">Vývojová verze</p>

        {user && workspace ? (
          <div className="flex items-center gap-3">
            <div
              aria-hidden="true"
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-brand-100 text-sm font-semibold text-brand-700"
            >
              {user.email.charAt(0).toUpperCase()}
            </div>
            <div className="text-sm leading-tight">
              <p className="font-medium text-slate-900">{user.email}</p>
              <p className="text-slate-500">
                {workspace.name} · {roleLabel(workspace.role)}
              </p>
            </div>
            <Button
              type="button"
              variant="secondary"
              onClick={() => {
                void handleLogout();
              }}
            >
              Odhlásit se
            </Button>
          </div>
        ) : null}
      </div>

      <nav
        id="app-mobile-navigation"
        aria-label="Navigace aplikace"
        hidden={!isMenuOpen}
        className="flex flex-col border-t border-slate-200 py-1 md:hidden"
      >
        <AppNavGroups />
        {user && workspace ? (
          <div className="mx-4 mt-2 border-t border-slate-200 pt-3">
            <p className="px-2 text-sm font-medium text-slate-900">{user.email}</p>
            <p className="px-2 text-xs text-slate-500">
              {workspace.name} · {roleLabel(workspace.role)}
            </p>
            <Button
              type="button"
              variant="secondary"
              className="mt-2 w-full"
              onClick={() => {
                void handleLogout();
              }}
            >
              Odhlásit se
            </Button>
          </div>
        ) : null}
      </nav>
    </header>
  );
}
