import { Link } from "@tanstack/react-router";

import { APP_NAV_ITEMS } from "@/components/app/navItems";
import { LogoMark } from "@/components/ui/LogoMark";
import { NavItem } from "@/components/ui/NavItem";

export function AppSidebar() {
  return (
    <aside className="hidden w-64 flex-col border-r border-slate-200 bg-white md:flex">
      <div className="border-b border-slate-200 px-6 py-4">
        <Link to="/" className="flex items-center gap-2 text-lg font-semibold text-slate-900">
          <LogoMark className="h-7 w-7" />
          Rentierio
        </Link>
      </div>
      <nav aria-label="Navigace aplikace" className="flex flex-1 flex-col gap-1 p-4">
        {APP_NAV_ITEMS.map((item) => (
          <NavItem key={item.label} {...item} />
        ))}
      </nav>
    </aside>
  );
}
