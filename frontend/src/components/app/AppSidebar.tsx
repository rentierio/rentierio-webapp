import { Link } from "@tanstack/react-router";

import { AppNavGroups } from "@/components/app/AppNavGroups";
import { LogoMark } from "@/components/ui/LogoMark";

export function AppSidebar() {
  return (
    <aside className="hidden w-64 flex-col border-r border-slate-200 bg-white md:flex">
      {/* Fixed to the same h-16 as AppHeader's own desktop bar — their
          content differs (logo+text here vs. avatar+text+button there), so
          matching padding alone doesn't guarantee matching height; a
          shared fixed height (each side vertically centering its own
          content) is what actually keeps the two border-b lines meeting at
          the same point instead of stepping. */}
      <div className="flex h-16 items-center border-b border-slate-200 px-6">
        <Link to="/" className="flex items-center gap-2 text-lg font-semibold text-slate-900">
          <LogoMark className="h-7 w-7" />
          Rentierio
        </Link>
      </div>
      <nav aria-label="Navigace aplikace" className="flex flex-1 flex-col">
        <AppNavGroups />
      </nav>
    </aside>
  );
}
