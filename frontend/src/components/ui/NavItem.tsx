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
    <Link
      to={props.to}
      className="flex items-center gap-3 rounded-md px-3 py-2 text-sm font-medium text-slate-700 hover:bg-slate-100"
      activeProps={{ className: "bg-brand-50 text-brand-700" }}
    >
      {icon}
      <span>{label}</span>
    </Link>
  );
}
