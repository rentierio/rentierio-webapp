import { zodResolver } from "@hookform/resolvers/zod";
import { Link, useNavigate, useParams } from "@tanstack/react-router";
import { useForm } from "react-hook-form";
import { z } from "zod";

import type { PropertyDetail } from "@/api/properties";
import { ApiRequestError } from "@/api/properties";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { useUpdateProperty } from "@/api/useUpdateProperty";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { PageHeading } from "@/components/ui/PageHeading";
import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import { addressSchema, basicInfoSchema } from "@/components/properties/wizard/wizardSchemas";

const propertyEditSchema = basicInfoSchema.merge(addressSchema);
type PropertyEditValues = z.infer<typeof propertyEditSchema>;

export function PropertyEditPage() {
  const { propertyId } = useParams({ from: "/app/properties/$propertyId/edit" });
  const propertyQuery = usePropertyDetail(propertyId);

  if (propertyQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme nemovitost…</p>;
  }

  if (propertyQuery.isError) {
    return (
      <Alert tone="warning" title="Tato nemovitost nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  if (propertyQuery.data.status !== "active") {
    return (
      <Alert tone="warning" title="Archivovanou nemovitost nelze upravovat.">
        <Link
          to="/app/properties/$propertyId"
          params={{ propertyId }}
          className="font-medium underline"
        >
          Zpět na detail nemovitosti
        </Link>
      </Alert>
    );
  }

  return <PropertyEditForm property={propertyQuery.data} />;
}

function PropertyEditForm({ property }: { property: PropertyDetail }) {
  const navigate = useNavigate();
  const updateProperty = useUpdateProperty(property.id);

  const {
    register,
    handleSubmit,
    setError,
    formState: { errors },
  } = useForm<PropertyEditValues>({
    resolver: zodResolver(propertyEditSchema),
    defaultValues: {
      name: property.name,
      note: property.note ?? "",
      street: property.street,
      houseNumber: property.houseNumber,
      addressLine2: property.addressLine2 ?? "",
      city: property.city,
      postalCode: property.postalCode,
      countryCode: property.countryCode,
    },
  });

  async function onSubmit(values: PropertyEditValues) {
    try {
      await updateProperty.mutateAsync({
        name: values.name.trim(),
        street: values.street.trim(),
        houseNumber: values.houseNumber.trim(),
        addressLine2: values.addressLine2.trim() || null,
        city: values.city.trim(),
        postalCode: values.postalCode.trim(),
        countryCode: values.countryCode.trim().toUpperCase(),
        note: values.note.trim() || null,
      });
      void navigate({ to: "/app/properties/$propertyId", params: { propertyId: property.id } });
    } catch (error) {
      setError("root", {
        message:
          error instanceof ApiRequestError && error.code === "property_not_found"
            ? "Tato nemovitost nebyla nalezena."
            : "Změny se nepodařilo uložit.",
      });
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <nav className="text-sm text-slate-500">
        <Link to="/app/properties" className="hover:text-slate-700 hover:underline">
          Nemovitosti
        </Link>
        <span> · </span>
        <Link
          to="/app/properties/$propertyId"
          params={{ propertyId: property.id }}
          className="hover:text-slate-700 hover:underline"
        >
          {property.name}
        </Link>
        <span> · Upravit</span>
      </nav>

      <PageHeading title="Upravit nemovitost" description={property.name} />

      {errors.root ? <Alert tone="warning">{errors.root.message}</Alert> : null}

      <form onSubmit={(event) => void handleSubmit(onSubmit)(event)} noValidate className="flex flex-col gap-6">
        <Card className="flex flex-col gap-4">
          <p className="text-sm font-semibold text-slate-900">Základní informace</p>
          <TextInput
            label="Interní název nemovitosti"
            hint={errors.name?.message}
            aria-invalid={errors.name ? true : undefined}
            {...register("name")}
          />
          <TextareaInput
            label="Poznámka (nepovinné)"
            hint={errors.note?.message}
            {...register("note")}
          />
        </Card>

        <Card className="grid gap-4 sm:grid-cols-2">
          <p className="text-sm font-semibold text-slate-900 sm:col-span-2">Adresa</p>
          <TextInput label="Ulice" hint={errors.street?.message} {...register("street")} />
          <TextInput
            label="Číslo popisné"
            hint={errors.houseNumber?.message}
            {...register("houseNumber")}
          />
          <TextInput
            label="Doplňující adresa (nepovinné)"
            className="sm:col-span-2"
            hint={errors.addressLine2?.message}
            {...register("addressLine2")}
          />
          <TextInput label="Město" hint={errors.city?.message} {...register("city")} />
          <TextInput label="PSČ" hint={errors.postalCode?.message} {...register("postalCode")} />
          <TextInput
            label="Země (dvoupísmenný kód)"
            maxLength={2}
            hint={errors.countryCode?.message}
            {...register("countryCode")}
          />
        </Card>

        <div className="flex justify-between gap-3">
          <Link
            to="/app/properties/$propertyId"
            params={{ propertyId: property.id }}
            className="text-sm font-medium text-slate-600 hover:underline"
          >
            Zrušit
          </Link>
          <Button type="submit" disabled={updateProperty.isPending}>
            {updateProperty.isPending ? "Ukládáme…" : "Uložit změny"}
          </Button>
        </div>
      </form>
    </div>
  );
}
