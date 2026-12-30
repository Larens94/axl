import {
  Alert,
  Anchor,
  Button,
  Card,
  Center,
  Checkbox,
  Group,
  Loader,
  Select,
  SimpleGrid,
  Stack,
  Table,
  Text,
  TextInput,
  Title,
} from "@mantine/core";
import { type FormEvent, useCallback, useEffect, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  type AxlField,
  type AxlRow,
  type AxlSurface,
  contentOf,
  detailPath,
  loadSurface,
  parseValues,
  show,
  submit,
} from "./generated/axl-client";
import { forms, isSurface } from "./routes";

const BASE = "/_axl";

/** Draws any AXL surface with Mantine. No application rule lives here. */
export function Surface({ path }: { path: string }) {
  const [surface, setSurface] = useState<AxlSurface>();
  const [error, setError] = useState<string>();
  const load = useCallback(async () => {
    try {
      const loaded = await loadSurface(BASE, path);
      if (loaded) setSurface(loaded);
      else window.location.assign("/login");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }, [path]);
  useEffect(() => void load(), [load]);

  if (error) return <Alert color="red">{error}</Alert>;
  if (!surface)
    return (
      <Center h={200}>
        <Loader />
      </Center>
    );
  if (surface.kind === "form")
    return (
      <Card withBorder maw={560}>
        <Title order={3} mb="md">
          {surface.title}
        </Title>
        <AxlForm
          fields={surface.fields}
          submitTo={surface.submit}
          label={surface.submit_label}
          onDone={load}
        />
      </Card>
    );

  const { rows, record, error: failure } = contentOf(surface.data);
  const create = forms.find((form) => form.startsWith(`${path}/`));
  return (
    <Stack>
      <Group justify="space-between">
        <Title order={2} tt="capitalize">
          {surface.title}
        </Title>
        {rows && create && (
          <Button component={Link} to={create}>
            Nuovo
          </Button>
        )}
      </Group>
      {failure && <Alert color="red">{failure}</Alert>}
      {rows && <List fields={surface.fields} rows={rows} detail={surface.detail} />}
      {record && <Detail fields={surface.fields} record={record} />}
      {surface.actions.length > 0 && (
        <Group align="end">
          {surface.actions.map((action) => (
            <AxlForm
              key={action.submit}
              fields={action.fields}
              submitTo={action.submit}
              label={action.label}
              onDone={load}
            />
          ))}
        </Group>
      )}
    </Stack>
  );
}

function List(props: { fields: AxlField[]; rows: AxlRow[]; detail: string | null }) {
  if (props.rows.length === 0) return <Text c="dimmed">Nessun elemento.</Text>;
  const columns = props.fields.filter((field) => field.name !== "id");
  return (
    <Table.ScrollContainer minWidth={600}>
      <Table striped highlightOnHover>
        <Table.Thead>
          <Table.Tr>
            {columns.map((field) => (
              <Table.Th key={field.name}>{field.label.replaceAll("_", " ")}</Table.Th>
            ))}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {props.rows.map((row, index) => {
            const to = detailPath(props.detail, row);
            return (
              <Table.Tr key={String(row.id ?? index)}>
                {columns.map((field, column) => (
                  <Table.Td key={field.name}>
                    {to && column === 0 ? (
                      <Anchor component={Link} to={to}>
                        {show(row[field.name])}
                      </Anchor>
                    ) : (
                      show(row[field.name])
                    )}
                  </Table.Td>
                ))}
              </Table.Tr>
            );
          })}
        </Table.Tbody>
      </Table>
    </Table.ScrollContainer>
  );
}

function Detail({ fields, record }: { fields: AxlField[]; record: AxlRow }) {
  const names = fields.length ? fields : Object.keys(record).map((name) => ({ name, label: name }));
  return (
    <Card withBorder>
      <SimpleGrid cols={{ base: 1, sm: 2 }}>
        {names.map((field) => (
          <div key={field.name}>
            <Text size="sm" c="dimmed">
              {field.label.replaceAll("_", " ")}
            </Text>
            <Text>{show(record[field.name])}</Text>
          </div>
        ))}
      </SimpleGrid>
    </Card>
  );
}

function AxlForm(props: {
  fields: AxlField[];
  submitTo: string;
  label: string;
  onDone: () => void;
}) {
  const navigate = useNavigate();
  const [text, setText] = useState<Record<string, string>>({});
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const set = (name: string, value: string) => setText((old) => ({ ...old, [name]: value }));

  async function send(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(undefined);
    const outcome = await submit(BASE, props.submitTo, parseValues(props.fields, text)).catch(
      (): { error?: string; redirect?: string } => ({ error: "servizio_non_raggiungibile" }),
    );
    setBusy(false);
    if (outcome.error) setError(outcome.error);
    else if (outcome.redirect && isSurface(outcome.redirect)) navigate(outcome.redirect);
    else if (outcome.redirect) window.location.assign(outcome.redirect);
    if (!outcome.error) props.onDone();
  }

  return (
    <form onSubmit={send}>
      <Stack gap="sm">
        {props.fields.map((field) => {
          const common = {
            label: field.label.replaceAll("_", " "),
            required: field.required,
            name: field.name,
          };
          if (field.type === "bool")
            return (
              <Checkbox
                key={field.name}
                name={field.name}
                label={common.label}
                checked={text[field.name] === "true"}
                onChange={(event) => set(field.name, String(event.currentTarget.checked))}
              />
            );
          if (field.options)
            return (
              <Select
                key={field.name}
                {...common}
                data={field.options}
                value={text[field.name] ?? null}
                onChange={(value) => set(field.name, value ?? "")}
              />
            );
          return (
            <TextInput
              key={field.name}
              {...common}
              type={inputType(field)}
              value={text[field.name] ?? ""}
              onChange={(event) => set(field.name, event.currentTarget.value)}
            />
          );
        })}
        {error && (
          <Alert color="red" role="alert">
            {error.replaceAll("_", " ")}
          </Alert>
        )}
        <Group>
          <Button type="submit" loading={busy} variant={props.fields.length ? "filled" : "light"}>
            {props.label}
          </Button>
        </Group>
      </Stack>
    </form>
  );
}

function inputType(field: AxlField): string {
  if (field.name.includes("password")) return "password";
  if (field.type === "email") return "email";
  return ["int", "float", "money"].includes(field.type) ? "number" : "text";
}
