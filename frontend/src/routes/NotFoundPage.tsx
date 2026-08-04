import { Link } from "@tanstack/react-router";

import { buttonClasses } from "@/components/ui/buttonVariants";
import { PublicFooter } from "@/components/public/PublicFooter";
import { PublicHeader } from "@/components/public/PublicHeader";

export function NotFoundPage() {
  return (
    <div className="mx-auto flex min-h-[60vh] max-w-xl flex-col items-center justify-center px-4 text-center">
      <p className="text-sm font-medium text-brand-600">404</p>
      <h1 className="mt-2 text-2xl font-semibold text-slate-900">
        Stránka nenalezena
      </h1>
      <p className="mt-2 text-sm text-slate-600">
        Požadovaná stránka neexistuje nebo byla přesunuta.
      </p>
      <Link to="/" className={buttonClasses("primary", "mt-6")}>
        Zpět na úvodní stránku
      </Link>
    </div>
  );
}

// The router's `defaultNotFoundComponent`: an entirely unmatched URL never
// matches any layout route in the flat route tree in router.tsx, so it
// falls straight through to this default rather than PublicLayout or
// AppLayout. Rendering the public header/footer directly here keeps a
// consistent, navigable page instead of a bare one.
export function RootNotFound() {
  return (
    <div className="flex min-h-screen flex-col">
      <PublicHeader />
      <main className="flex-1">
        <NotFoundPage />
      </main>
      <PublicFooter />
    </div>
  );
}
