import { Link } from "@tanstack/react-router";

export function CheckEmailPage() {
  return (
    <div className="mx-auto max-w-md px-4 py-16 sm:px-6">
      <Link to="/login" className="text-sm font-medium text-brand-600 hover:text-brand-700">
        ← Zpět na přihlášení
      </Link>

      <h1 className="mt-6 text-2xl font-semibold tracking-tight text-slate-900">
        Zkontrolujte svůj e-mail
      </h1>

      <div className="mt-4 flex flex-col gap-3 text-sm text-slate-600">
        <p>
          Pokud je zadaná e-mailová adresa schválená, poslali jsme na ni přihlašovací odkaz.
        </p>
        <p>Odkaz je platný po omezenou dobu a lze jej použít pouze jednou.</p>
        <p>Zpráva se vám nemusí zobrazit hned — zkontrolujte prosím i složku se spamem.</p>
        <p>Další odkaz si můžete vyžádat, opakované žádosti však mohou být dočasně omezeny.</p>
      </div>
    </div>
  );
}
