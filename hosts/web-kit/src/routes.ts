import manifest from "./generated/ui.json" with { type: "json" };

type Surface = { path: string };

const all = (kind: "pages" | "forms" | "drawers" | "modals"): string[] =>
  manifest.uis.flatMap((ui) => (ui[kind] as Surface[]).map((surface) => surface.path));

export const appName: string = manifest.app;
export const pages = all("pages").filter((path) => !path.includes("{") && !path.includes("/demo"));
export const forms = all("forms");
/** Every path drawn by this host; all others belong to the AXL server. */
export const surfaces = [...all("forms"), ...all("pages"), ...all("drawers"), ...all("modals")];

export const isSurface = (path: string) =>
  surfaces.some((template) =>
    new RegExp(`^${template.replace(/\{[^}]+\}/g, "[^/]+")}/?$`).test(path),
  );
