import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

export type AlertTone = "info" | "warning";

const TONE_CLASSES: Record<AlertTone, string> = {
  info: "border-brand-200 bg-brand-50 text-brand-700",
  warning: "border-amber-200 bg-amber-50 text-amber-900",
};

export function Alert({
  tone = "info",
  title,
  children,
}: {
  tone?: AlertTone;
  title?: string;
  children: ReactNode;
}) {
  return (
    <div
      role="status"
      className={cn("rounded-md border px-4 py-3 text-sm", TONE_CLASSES[tone])}
    >
      {title ? <p className="font-medium">{title}</p> : null}
      <div className={title ? "mt-1" : undefined}>{children}</div>
    </div>
  );
}
