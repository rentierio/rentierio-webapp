import { useEffect } from "react";

import { Outlet, useNavigate } from "@tanstack/react-router";

import { useAuth } from "@/auth/useAuth";
import { AppHeader } from "@/components/app/AppHeader";
import { AppSidebar } from "@/components/app/AppSidebar";

// Protects the entire /app/* branch: a single top-level layout route (see
// router.tsx) means every current and future page under /app is covered
// here without repeating this check per-page.
export function AppLayout() {
  const { status } = useAuth();
  const navigate = useNavigate();

  useEffect(() => {
    if (status === "unauthenticated") {
      void navigate({ to: "/login" });
    }
  }, [status, navigate]);

  if (status !== "authenticated") {
    // Covers both "loading" (the one-shot refresh-on-reload attempt is
    // still in flight) and "unauthenticated" (redirect above is about to
    // take effect) — never render application content or leak it for a
    // frame while a redirect is pending.
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-50">
        <p className="text-sm text-slate-500">Načítání…</p>
      </div>
    );
  }

  return (
    <div className="flex min-h-screen bg-slate-50">
      <AppSidebar />
      {/* min-w-0 on both flex children below: a flex item's default
          min-width is `auto`, which lets its own intrinsic content size
          (e.g. a page's wide table, before its own overflow-x-auto ever
          gets a chance to kick in) push this whole column — and with it
          the entire app shell, sidebar included — wider than the
          viewport, instead of the table just scrolling internally on its
          own. Without this, no page's own `overflow-x-auto` wrapper can
          ever do its job on a narrow (mobile) viewport. */}
      <div className="flex min-w-0 flex-1 flex-col">
        <AppHeader />
        <main className="min-w-0 flex-1 p-4 sm:p-6">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
