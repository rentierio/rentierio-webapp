import type { ReactNode } from "react";

import { Link, type LinkProps } from "@tanstack/react-router";

interface ActiveNavItemProps {
  label: string;
  to: LinkProps["to"];
  icon?: ReactNode;
  planned?: false;
}

interface PlannedNavItemProps {
  label: string;
  icon?: ReactNode;
  planned: true;
}

export function NavItem(props: ActiveNavItemProps | PlannedNavItemProps) {
  const { label, icon } = props;

  if (props.planned) {
    // A plain, non-interactive element: `aria-disabled` is meant for
    // elements with an interactive role, which this isn't — the visible
    // "Připravujeme" text already conveys its status to everyone.
    return (
      <span className="flex items-center gap-3 rounded-md px-3 py-2 text-sm text-slate-400">
        {icon}
        <span className="flex-1">{label}</span>
        <span className="text-xs text-slate-400">Připravujeme</span>
      </span>
    );
  }

  return (
    // Styled via the `data-status="active"` attribute Link already sets,
    // not `activeProps.className` — TanStack Router concatenates that
    // onto the base className, and Tailwind's generated stylesheet order
    // (not usage order) then decides which same-specificity class wins.
    // That left the active item's text color never actually applying.
    // `!` (important) here makes the active styles win unconditionally,
    // including over `hover:bg-slate-100`.
    <Link
      to={props.to}
      className="flex items-center gap-3 rounded-md px-3 py-2 text-sm font-medium text-slate-700 hover:bg-slate-100 data-[status=active]:!bg-brand-50 data-[status=active]:!text-brand-700"
    >
      {icon}
      <span>{label}</span>
    </Link>
  );
}
