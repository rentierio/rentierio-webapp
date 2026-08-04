import { Link } from "@tanstack/react-router";

import { buttonClasses } from "@/components/ui/buttonVariants";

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
