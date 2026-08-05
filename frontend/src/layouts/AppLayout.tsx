import { useEffect } from "react";

import { Outlet, useNavigate } from "@tanstack/react-router";

import { useAuth } from "@/auth/AuthContext";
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
      <div className="flex flex-1 flex-col">
        <AppHeader />
        <main className="flex-1 p-4 sm:p-6">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
