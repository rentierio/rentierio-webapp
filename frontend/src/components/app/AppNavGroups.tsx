import { Link } from "@tanstack/react-router";

import { APP_NAV_GROUPS, APP_PRIMARY_ACTION } from "@/components/app/navItems";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { NavItem } from "@/components/ui/NavItem";

// Shared by `AppSidebar` (desktop) and `AppHeader` (mobile disclosure) so
// the primary action and grouped structure only need to be gotten right in
// one place — both surfaces render the exact same nav tree.
export function AppNavGroups() {
  return (
    <>
      <div className="p-4 pb-2">
        <Link to={APP_PRIMARY_ACTION.to} className={`${buttonClasses("primary")} w-full`}>
          {APP_PRIMARY_ACTION.label}
        </Link>
      </div>
      <div className="flex flex-col gap-1 px-4 pb-4 pt-2">
        {APP_NAV_GROUPS.map((group, index) => (
          <div key={group.label ?? `group-${index}`}>
            {group.label ? (
              <p className="mb-1 ml-3 mt-3.5 text-[11px] font-medium uppercase tracking-[0.06em] text-slate-400">
                {group.label}
              </p>
            ) : null}
            <div className="flex flex-col gap-1">
              {group.items.map((item) => (
                <NavItem key={item.label} {...item} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </>
  );
}
