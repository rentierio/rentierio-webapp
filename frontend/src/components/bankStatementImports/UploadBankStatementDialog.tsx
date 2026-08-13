import { useRef, useState } from "react";

import type { BankStatementFormat, CreateBankStatementImportInput } from "@/api/bankStatementImports";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Dialog } from "@/components/ui/Dialog";
import { SelectInput } from "@/components/ui/SelectInput";

const FORMAT_OPTIONS: Record<BankStatementFormat, string> = {
  abo: "ABO / GPC",
  fio_csv: "Fio banka (CSV)",
};

/** ABO/GPC is a single-byte Windows-1250 export every Czech bank's
 * internet banking offers; decoding it as UTF-8 would corrupt every
 * Czech diacritic in a client-name/description field before the text
 * ever reaches the backend's own character-position parser — see
 * `domain::bank_statement_import::parse_abo`'s doc comment. Fio's CSV
 * export is plain UTF-8 text. */
const FORMAT_ENCODINGS: Record<BankStatementFormat, string> = {
  abo: "windows-1250",
  fio_csv: "utf-8",
};

const FORMAT_FILE_EXTENSIONS: Record<BankStatementFormat, string> = {
  abo: ".gpc,.txt",
  fio_csv: ".csv,.txt",
};

export function UploadBankStatementDialog({
  open,
  onClose,
  onSubmit,
  isPending,
  errorMessage,
}: {
  open: boolean;
  onClose: () => void;
  onSubmit: (input: CreateBankStatementImportInput) => void;
  isPending: boolean;
  errorMessage: string | null;
}) {
  const [format, setFormat] = useState<BankStatementFormat>("abo");
  const [file, setFile] = useState<File | null>(null);
  const [decodeError, setDecodeError] = useState<string | null>(null);
  // `isPending` (the create-import mutation) only becomes true once the
  // mutation itself starts, which is *after* `file.arrayBuffer()` and
  // the `TextDecoder` call below have already resolved — without this,
  // the submit button stays enabled during that read/decode window and
  // a fast second click starts a second import (whose rows would all
  // come back as duplicates of the first).
  const [isReading, setIsReading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const busy = isPending || isReading;

  const reset = () => {
    setFile(null);
    setDecodeError(null);
    if (fileInputRef.current) {
      fileInputRef.current.value = "";
    }
  };

  const closeAndReset = () => {
    reset();
    onClose();
  };

  return (
    <Dialog
      open={open}
      onClose={() => {
        if (!busy) closeAndReset();
      }}
      title="Nahrát bankovní výpis"
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (!file || busy) return;
          setDecodeError(null);
          setIsReading(true);
          void file
            .arrayBuffer()
            .then((buffer) => {
              const content = new TextDecoder(FORMAT_ENCODINGS[format]).decode(buffer);
              onSubmit({ format, fileName: file.name, content });
            })
            .catch(() => {
              setDecodeError("Soubor se nepodařilo přečíst.");
            })
            .finally(() => {
              setIsReading(false);
            });
        }}
      >
        <div className="flex flex-col gap-4">
          <SelectInput
            label="Formát výpisu"
            value={format}
            onChange={(event) => {
              setFormat(event.target.value as BankStatementFormat);
              reset();
            }}
          >
            {Object.entries(FORMAT_OPTIONS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </SelectInput>
          <div className="flex flex-col gap-1">
            <label htmlFor="bank-statement-file" className="text-sm font-medium text-slate-800">
              Soubor výpisu
            </label>
            <input
              ref={fileInputRef}
              id="bank-statement-file"
              type="file"
              accept={FORMAT_FILE_EXTENSIONS[format]}
              onChange={(event) => {
                setDecodeError(null);
                setFile(event.target.files?.[0] ?? null);
              }}
              className="rounded-md border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 file:mr-3 file:rounded file:border-0 file:bg-slate-100 file:px-3 file:py-1 file:text-sm file:font-medium file:text-slate-700"
            />
          </div>
        </div>
        {decodeError ?? errorMessage ? (
          <div className="mt-3">
            <Alert tone="warning">{decodeError ?? errorMessage}</Alert>
          </div>
        ) : null}
        <div className="mt-6 flex justify-end gap-3">
          <Button type="button" variant="secondary" disabled={busy} onClick={closeAndReset}>
            Zrušit
          </Button>
          <Button type="submit" disabled={!file || busy}>
            {busy ? "Zpracováváme…" : "Nahrát a naimportovat"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
