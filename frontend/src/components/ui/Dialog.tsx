import { useEffect, useId, useRef } from "react";
import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

export interface DialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  className?: string;
}

/**
 * A native `<dialog>`-backed modal. `showModal()` gives us correct focus
 * trapping and top-layer stacking for free (per the HTML spec), which is
 * why this is preferred over hand-rolling a focus trap — see CLAUDE.md's
 * guidance to avoid a custom dialog implementation unless one is clearly
 * warranted. Escape and the native `close` event both route through
 * `onClose` so callers have one place to reset state.
 */
export function Dialog({ open, onClose, title, children, className }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const node = ref.current;
    if (!node) {
      return;
    }
    // jsdom (used by Vitest component tests) does not implement
    // `showModal()`/`close()` as of this writing, only the plain `open`
    // attribute reflection — fall back to toggling that directly so tests
    // can still find and interact with the dialog. Every real browser
    // (including Playwright's Chromium) takes the branches above instead,
    // getting the genuine focus trap.
    if (open && !node.open) {
      if (typeof node.showModal === "function") {
        node.showModal();
      } else {
        node.setAttribute("open", "");
      }
    } else if (!open && node.open) {
      if (typeof node.close === "function") {
        node.close();
      } else {
        node.removeAttribute("open");
      }
    }
  }, [open]);

  useEffect(() => {
    const node = ref.current;
    if (!node) {
      return;
    }
    const handleClose = () => onClose();
    // The "cancel" event (Escape) fires before "close" and is
    // cancelable — preventing it here would keep the dialog open, so we
    // deliberately let it proceed and just also notify onClose via the
    // "close" listener above. No separate handling needed.
    node.addEventListener("close", handleClose);
    return () => {
      node.removeEventListener("close", handleClose);
    };
  }, [onClose]);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      className={cn(
        "fixed inset-0 m-auto w-full max-w-md rounded-lg border border-slate-200 bg-white p-6 shadow-lg backdrop:bg-slate-900/50",
        className,
      )}
    >
      <h2 id={titleId} className="text-lg font-semibold text-slate-900">
        {title}
      </h2>
      <div className="mt-3 text-sm text-slate-600">{children}</div>
    </dialog>
  );
}
