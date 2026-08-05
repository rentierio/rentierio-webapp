import { cn } from "@/lib/cn";

export interface StepperProps {
  steps: string[];
  currentStepIndex: number;
}

/** A linear wizard progress indicator. Every step before `currentStepIndex`
 * is shown completed (a checkmark), not just a different color, so status
 * is never conveyed by color alone. Labels are hidden visually on narrow
 * screens (replaced by the "Krok X z N" summary below) but stay in the DOM
 * for screen readers via `sr-only`. */
export function Stepper({ steps, currentStepIndex }: StepperProps) {
  return (
    <div>
      <nav aria-label="Průběh průvodce">
        <ol className="flex flex-wrap items-center gap-x-4 gap-y-2">
          {steps.map((label, index) => {
            const isCompleted = index < currentStepIndex;
            const isCurrent = index === currentStepIndex;
            return (
              <li key={label} className="flex items-center gap-2">
                <span
                  aria-current={isCurrent ? "step" : undefined}
                  className={cn(
                    "flex h-7 w-7 shrink-0 items-center justify-center rounded-full border text-xs font-semibold",
                    isCompleted && "border-brand-600 bg-brand-600 text-white",
                    isCurrent && "border-brand-600 text-brand-700",
                    !isCompleted && !isCurrent && "border-slate-300 text-slate-500",
                  )}
                >
                  {isCompleted ? "✓" : index + 1}
                  <span className="sr-only">
                    {isCompleted
                      ? ": dokončený krok"
                      : isCurrent
                        ? ": aktuální krok"
                        : ": nadcházející krok"}
                  </span>
                </span>
                <span
                  className={cn(
                    "hidden text-sm sm:inline",
                    isCurrent ? "font-semibold text-slate-900" : "text-slate-500",
                  )}
                >
                  {label}
                </span>
              </li>
            );
          })}
        </ol>
      </nav>
      <p className="mt-2 text-sm font-medium text-slate-700 sm:hidden">
        Krok {currentStepIndex + 1} z {steps.length}: {steps[currentStepIndex]}
      </p>
    </div>
  );
}
