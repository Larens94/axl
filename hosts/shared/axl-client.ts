// Client for `axl-ui-data/1`. Copied into each host by its sync script.
// It knows the protocol, never the application.

export type AxlField = {
  name: string;
  type: string;
  label: string;
  required: boolean;
  options: { value: string; label: string }[] | null;
};

export type AxlRow = Record<string, unknown>;

export type AxlAction = { label: string; submit: string; fields: AxlField[] };

export type AxlSurface =
  | {
      kind: "form";
      path: string;
      title: string;
      submit: string;
      submit_label: string;
      fields: AxlField[];
    }
  | {
      kind: "page" | "drawer" | "modal";
      path: string;
      title: string;
      detail: string | null;
      fields: AxlField[];
      actions: AxlAction[];
      data: unknown;
    };

export type AxlOutcome = { error?: string; redirect?: string };

/** `null` means that the caller has to sign in. */
export async function loadSurface(base: string, path: string): Promise<AxlSurface | null> {
  const response = await fetch(base + path, {
    credentials: "include",
    headers: { accept: "application/axl-ui+json" },
  });
  if (response.status === 401) return null;
  const body = await response.json();
  if (body?.protocol !== "axl-ui-data/1") {
    throw new Error(typeof body?.error === "string" ? body.error : `http_${response.status}`);
  }
  return body as AxlSurface;
}

export async function submit(base: string, path: string, values: AxlRow): Promise<AxlOutcome> {
  const response = await fetch(base + path, {
    method: "POST",
    credentials: "include",
    headers: { accept: "application/axl-ui+json", "content-type": "application/json" },
    body: JSON.stringify(values),
  });
  const body = await response.json().catch(() => ({}));
  if (!response.ok || body?.error) return { error: String(body?.error ?? response.status) };
  return { redirect: body?.redirect };
}

/** Data of a page: either the rows of a list or the fields of one record. */
export function contentOf(data: unknown): { rows?: AxlRow[]; record?: AxlRow; error?: string } {
  if (data && typeof data === "object") {
    const object = data as AxlRow;
    if (typeof object.error === "string") return { error: object.error };
    const value = "ok" in object ? object.ok : object;
    if (Array.isArray(value)) return { rows: value as AxlRow[] };
    if (value && typeof value === "object") {
      const items = (value as AxlRow).items;
      return Array.isArray(items) ? { rows: items as AxlRow[] } : { record: value as AxlRow };
    }
    return { record: { valore: value } };
  }
  return { record: { valore: data } };
}

/** Text typed by a person, converted to the declared type. */
export function parseValues(fields: AxlField[], text: Record<string, string>): AxlRow {
  const values: AxlRow = {};
  for (const field of fields) {
    const raw = (text[field.name] ?? "").trim();
    if (field.type === "bool") values[field.name] = raw === "true";
    else if (raw === "") {
      if (field.required) values[field.name] = "";
    } else if (["int", "float", "money"].includes(field.type) && !Number.isNaN(Number(raw)))
      values[field.name] = Number(raw);
    else values[field.name] = raw;
  }
  return values;
}

export function show(value: unknown): string {
  if (value === null || value === undefined) return "—";
  if (typeof value === "boolean") return value ? "Sì" : "No";
  return typeof value === "object" ? JSON.stringify(value) : String(value);
}

export function detailPath(template: string | null, row: AxlRow): string | null {
  const name = template?.match(/\{(.+)\}$/)?.[1];
  const value = name && row[name];
  return template && value
    ? template.replace(`{${name}}`, encodeURIComponent(String(value)))
    : null;
}
