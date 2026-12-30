import * as Linking from "expo-linking";
import { useCallback, useEffect, useState } from "react";
import { BackHandler, ScrollView, useColorScheme, View } from "react-native";
import {
  ActivityIndicator,
  Appbar,
  Button,
  Card,
  HelperText,
  List,
  MD3DarkTheme,
  MD3LightTheme,
  PaperProvider,
  SegmentedButtons,
  Switch,
  Text,
  TextInput,
} from "react-native-paper";
import { WebView } from "react-native-webview";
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
import manifest from "./generated/ui.json";

// Address of the AXL server as seen from the phone, e.g. http://192.168.1.10:8080
const SERVER = (process.env.EXPO_PUBLIC_AXL_URL ?? "http://127.0.0.1:8080").replace(/\/$/, "");

const paths = (kind: "pages" | "forms") =>
  manifest.uis.flatMap((ui) => (ui[kind] as { path: string }[]).map((surface) => surface.path));
const tabs = paths("pages")
  .filter((path) => !path.includes("{") && !path.includes("/demo"))
  .slice(0, 4);
const forms = paths("forms");

/** Native host for any AXL app: it draws surfaces, it decides nothing. */
export default function App() {
  const theme = useColorScheme() === "dark" ? MD3DarkTheme : MD3LightTheme;
  const [stack, setStack] = useState<string[]>([tabs[0]]);
  const [signIn, setSignIn] = useState(false);
  const path = stack[stack.length - 1];
  const open = (next: string) => setStack((old) => [...old, next]);
  const back = useCallback(() => setStack((old) => old.slice(0, -1)), []);

  useEffect(() => {
    const listener = BackHandler.addEventListener("hardwareBackPress", () => {
      if (stack.length < 2) return false;
      back();
      return true;
    });
    return () => listener.remove();
  }, [stack.length, back]);

  return (
    <PaperProvider theme={theme}>
      <View style={{ flex: 1, backgroundColor: theme.colors.background }}>
        <Appbar.Header>
          {stack.length > 1 && <Appbar.BackAction onPress={back} accessibilityLabel="Indietro" />}
          <Appbar.Content title={signIn ? "Accedi" : manifest.app} />
        </Appbar.Header>
        {signIn ? (
          // The session cookie is HttpOnly and shared with fetch on the device.
          <WebView
            source={{ uri: `${SERVER}/login` }}
            sharedCookiesEnabled
            thirdPartyCookiesEnabled={false}
            onNavigationStateChange={({ url, loading }) => {
              if (!loading && url.startsWith(`${SERVER}/home`)) {
                setSignIn(false);
                setStack([tabs[0]]);
              }
            }}
          />
        ) : (
          <Surface
            key={`${stack.length}:${path}`}
            path={path}
            open={open}
            onSignIn={() => setSignIn(true)}
          />
        )}
        {!signIn && tabs.length > 1 && (
          <SegmentedButtons
            style={{ margin: 12, marginBottom: 28 }}
            value={path}
            onValueChange={(next) => setStack([next])}
            buttons={tabs.map((tab) => ({ value: tab, label: tab.slice(1) || "home" }))}
          />
        )}
      </View>
    </PaperProvider>
  );
}

type Open = (path: string) => void;

function Surface({ path, open, onSignIn }: { path: string; open: Open; onSignIn: () => void }) {
  const [surface, setSurface] = useState<AxlSurface>();
  const [error, setError] = useState<string>();
  const load = useCallback(async () => {
    try {
      const loaded = await loadSurface(SERVER, path);
      if (loaded) setSurface(loaded);
      else onSignIn();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
    // `onSignIn` only switches the screen and never changes meaning.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path]);
  useEffect(() => void load(), [load]);

  if (error)
    return (
      <View style={{ flex: 1, padding: 16 }}>
        <Text>Server non raggiungibile: {error}</Text>
        <Button onPress={() => (setError(undefined), load())}>Riprova</Button>
      </View>
    );
  if (!surface) return <ActivityIndicator style={{ flex: 1 }} />;
  const content = surface.kind === "form" ? undefined : contentOf(surface.data);
  const create = forms.find((form) => form.startsWith(`${path}/`));
  return (
    <ScrollView
      style={{ flex: 1 }}
      contentContainerStyle={{ padding: 16, gap: 12 }}
      keyboardShouldPersistTaps="handled"
    >
      <Text variant="headlineSmall">{surface.title}</Text>
      {content?.error && <HelperText type="error">{readable(content.error)}</HelperText>}
      {content?.rows && create && (
        <Button mode="contained" onPress={() => open(create)}>
          Nuovo
        </Button>
      )}
      {content?.rows?.length === 0 && <Text>Nessun elemento.</Text>}
      {surface.kind !== "form" &&
        content?.rows?.map((row, index) => {
          const [first, ...rest] = surface.fields.filter((field) => field.name !== "id");
          const to = detailPath(surface.detail, row);
          return (
            <List.Item
              key={String(row.id ?? index)}
              title={first ? show(row[first.name]) : String(index + 1)}
              description={rest
                .slice(0, 3)
                .map((field) => `${readable(field.label)}: ${show(row[field.name])}`)
                .join("\n")}
              descriptionNumberOfLines={3}
              onPress={to ? () => open(to) : undefined}
            />
          );
        })}
      {surface.kind !== "form" && content?.record && (
        <Card>
          <Card.Content style={{ gap: 8 }}>
            {Object.entries(content.record).map(([name, value]) => (
              <View key={name}>
                <Text variant="labelMedium">{readable(name)}</Text>
                <Text selectable>{show(value)}</Text>
              </View>
            ))}
          </Card.Content>
        </Card>
      )}
      {surface.kind === "form" ? (
        <AxlForm
          fields={surface.fields}
          submitTo={surface.submit}
          label={surface.submit_label}
          open={open}
          onDone={load}
        />
      ) : (
        surface.actions.map((action) => (
          <AxlForm
            key={action.submit}
            fields={action.fields}
            submitTo={action.submit}
            label={action.label}
            open={open}
            onDone={load}
          />
        ))
      )}
    </ScrollView>
  );
}

function AxlForm(props: {
  fields: AxlField[];
  submitTo: string;
  label: string;
  open: Open;
  onDone: () => void;
}) {
  const [text, setText] = useState<Record<string, string>>({});
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const set = (name: string, value: string) => setText((old) => ({ ...old, [name]: value }));

  async function send() {
    setBusy(true);
    setError(undefined);
    const outcome = await submit(SERVER, props.submitTo, parseValues(props.fields, text)).catch(
      (): { error?: string; redirect?: string } => ({ error: "server_non_raggiungibile" }),
    );
    setBusy(false);
    if (outcome.error) return setError(outcome.error);
    const target = outcome.redirect;
    if (target?.startsWith("https://")) await Linking.openURL(target);
    else if (target && target.startsWith("/") && !props.submitTo.startsWith(`${target}/`))
      return props.open(target);
    props.onDone();
  }

  return (
    <View style={{ gap: 8 }}>
      {props.fields.map((field) =>
        field.type === "bool" ? (
          <View key={field.name} style={{ flexDirection: "row", alignItems: "center", gap: 12 }}>
            <Switch
              accessibilityLabel={readable(field.label)}
              value={text[field.name] === "true"}
              onValueChange={(value) => set(field.name, String(value))}
            />
            <Text>{readable(field.label)}</Text>
          </View>
        ) : field.options ? (
          <List.Section key={field.name} title={readable(field.label)}>
            {field.options.map((option) => (
              <List.Item
                key={option.value}
                title={option.label}
                onPress={() => set(field.name, option.value)}
                left={(style) => (
                  <List.Icon
                    {...style}
                    icon={text[field.name] === option.value ? "radiobox-marked" : "radiobox-blank"}
                  />
                )}
              />
            ))}
          </List.Section>
        ) : (
          <TextInput
            key={field.name}
            mode="outlined"
            label={readable(field.label) + (field.required ? " *" : "")}
            value={text[field.name] ?? ""}
            onChangeText={(value) => set(field.name, value)}
            secureTextEntry={field.name.includes("password")}
            autoCapitalize={field.type === "text" ? "sentences" : "none"}
            keyboardType={
              field.type === "email"
                ? "email-address"
                : ["int", "float", "money"].includes(field.type)
                  ? "numeric"
                  : "default"
            }
          />
        ),
      )}
      {error && <HelperText type="error">{readable(error)}</HelperText>}
      <Button mode="contained-tonal" loading={busy} disabled={busy} onPress={send}>
        {props.label}
      </Button>
    </View>
  );
}

const readable = (value: string) => value.replaceAll("_", " ");
