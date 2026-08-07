import { Link } from "@tanstack/react-router";

import { AppNavGroups } from "@/components/app/AppNavGroups";
import { LogoMark } from "@/components/ui/LogoMark";

export function AppSidebar() {
  return (
    <aside className="hidden w-64 flex-col border-r border-slate-200 bg-white md:flex">
      <div className="border-b border-slate-200 px-6 py-4">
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
