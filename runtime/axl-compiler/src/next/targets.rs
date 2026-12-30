use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde_json::json;

use super::ir::{GraphIr, GraphNode};
use super::ui;

pub fn generate(graph: &GraphIr, output: &Path) -> Result<()> {
    let rust_dir = output.join("rust");
    let react_dir = output.join("react");
    let sql_dir = output.join("sql");
    let agent_dir = output.join("agents");
    let block_dir = output.join("blocks");
    let flow_dir = output.join("flows");
    let http_dir = output.join("http");
    let ui_dir = output.join("ui");
    let provider_dir = output.join("providers");
    for directory in [
        &rust_dir,
        &react_dir,
        &sql_dir,
        &agent_dir,
        &block_dir,
        &flow_dir,
        &http_dir,
        &ui_dir,
        &provider_dir,
    ] {
        std::fs::create_dir_all(directory)?;
    }
    std::fs::write(rust_dir.join("axl_contracts.rs"), rust_contracts(graph))?;
    std::fs::write(react_dir.join("axl_slots.ts"), react_slots(graph))?;
    std::fs::write(react_dir.join("axl_routes.tsx"), react_routes(graph))?;
    std::fs::write(react_dir.join("axl_layouts.tsx"), react_layouts(graph))?;
    std::fs::write(react_dir.join("axl_registry.ts"), react_registry(graph))?;
    std::fs::write(sql_dir.join("schema.sql"), sql_schema(graph))?;
    std::fs::write(
        agent_dir.join("agents.json"),
        serde_json::to_string_pretty(&agent_manifest(graph))?,
    )?;
    std::fs::write(
        block_dir.join("open-blocks.json"),
        serde_json::to_string_pretty(&open_block_manifest(graph))?,
    )?;
    std::fs::write(
        flow_dir.join("flows.json"),
        serde_json::to_string_pretty(&flow_manifest(graph))?,
    )?;
    std::fs::write(
        http_dir.join("routes.json"),
        serde_json::to_string_pretty(&http_manifest(graph))?,
    )?;
    std::fs::write(
        ui_dir.join("pages.json"),
        serde_json::to_string_pretty(&ui::ui_manifest(graph))?,
    )?;
    std::fs::write(
        provider_dir.join("providers.json"),
        serde_json::to_string_pretty(&provider_manifest(graph))?,
    )?;
    std::fs::write(
        output.join("manifest.json"),
        serde_json::to_string_pretty(&target_manifest(graph))?,
    )?;
    Ok(())
}

pub fn provider_manifest(graph: &GraphIr) -> serde_json::Value {
    let providers = nodes(graph, "skill")
        .into_iter()
        .map(|skill| {
            let configs = children(graph, &skill.id, "config")
                .into_iter()
                .map(|config| {
                    if let Some(secret_ref) = config.metadata.get("secret_ref") {
                        return json!({
                            "name": config.name,
                            "type": config.type_name,
                            "secret_ref": secret_ref,
                            "value": null,
                        });
                    }
                    if let Some(env_ref) = config.metadata.get("env_ref") {
                        return json!({
                            "name": config.name,
                            "type": config.type_name,
                            "env_ref": env_ref,
                            "value": null,
                        });
                    }
                    let raw = config.metadata.get("value").cloned().unwrap_or_default();
                    json!({
                        "name": config.name,
                        "type": config.type_name,
                        "value": serde_json::from_str::<serde_json::Value>(&raw)
                            .unwrap_or(serde_json::Value::String(raw)),
                    })
                })
                .collect::<Vec<_>>();
            let requests = children(graph, &skill.id, "connector_request")
                .into_iter()
                .map(|request| {
                    json!({
                        "operation": request.name,
                        "method": request.metadata.get("method"),
                        "path": request.metadata.get("path"),
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "requests": requests,
                "name": skill.name,
                "capacity": skill.type_name,
                "implementation": skill.implementation,
                "config": configs,
                "effects": grants_for(&graph.effects, &skill.id),
                "capabilities": grants_for(&graph.capabilities, &skill.id),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "protocol": "axl-provider/1",
        "app": graph.app,
        "providers": providers,
    })
}

pub fn rust_contracts(graph: &GraphIr) -> String {
    let mut output = vec![
        "// Generated from AXL Semantic Graph IR. Do not edit.".to_string(),
        "#![allow(dead_code)]".to_string(),
        String::new(),
        "#[derive(Debug, Clone)]".to_string(),
        "pub struct NativeBinding {".to_string(),
        "    pub skill: &'static str,".to_string(),
        "    pub capacity: &'static str,".to_string(),
        "    pub target: &'static str,".to_string(),
        "}".to_string(),
        String::new(),
    ];

    for value in nodes(graph, "enum") {
        output.push("#[derive(Debug, Clone, PartialEq, Eq)]".into());
        output.push(format!("pub enum {} {{", value.name));
        for variant in children(graph, &value.id, "variant") {
            output.push(format!("    {},", rust_variant(&variant.name)));
        }
        output.push("}".into());
        output.push(String::new());
    }

    for entity in nodes(graph, "entity") {
        output.push("#[derive(Debug, Clone)]".into());
        output.push(format!("pub struct {} {{", entity.name));
        for field in children(graph, &entity.id, "field") {
            output.push(format!(
                "    pub {}: {},",
                rust_identifier(&field.name),
                rust_type(field.type_name.as_deref().unwrap_or("unit"))
            ));
        }
        output.push("}".into());
        output.push(String::new());
    }

    for capacity in nodes(graph, "capacity") {
        output.push(format!("pub trait {} {{", capacity.name));
        for operation in children(graph, &capacity.id, "operation") {
            if operation.metadata.get("idempotent").map(String::as_str) == Some("true") {
                output.push("    /// AXL contract: idempotent.".into());
            }
            let signature = operation.type_name.as_deref().unwrap_or("unit->unit");
            let (input, result) = signature.split_once("->").unwrap_or(("unit", "unit"));
            output.push(format!(
                "    fn {}(&self, input: {}) -> {};",
                rust_identifier(&operation.name),
                rust_type(input),
                rust_type(result)
            ));
        }
        output.push("}".into());
        output.push(String::new());
    }

    output.push("pub const AXL_NATIVE_BINDINGS: &[NativeBinding] = &[".into());
    for skill in nodes(graph, "skill") {
        if let Some(implementation) = &skill.implementation {
            output.push(format!(
                "    NativeBinding {{ skill: {:?}, capacity: {:?}, target: {:?} }},",
                skill.name,
                skill.type_name.as_deref().unwrap_or(""),
                implementation
            ));
        }
    }
    output.push("];".into());
    output.push(String::new());
    output.join("\n")
}

pub fn react_slots(graph: &GraphIr) -> String {
    let mut slots = Vec::new();
    for node in graph
        .nodes
        .iter()
        .filter(|node| matches!(node.kind.as_str(), "slot" | "hook"))
    {
        let owner = parent(graph, &node.id)
            .map(|value| value.name.clone())
            .unwrap_or_default();
        let provider = provider_for(graph, &node.id);
        let implementation = provider
            .as_ref()
            .and_then(|provider| graph.nodes.iter().find(|node| node.id == *provider))
            .and_then(|node| node.implementation.clone());
        slots.push(json!({
            "id": format!("{}.{}", owner, node.name),
            "kind": node.kind,
            "interface": node.type_name,
            "provider": provider.and_then(|id| graph.nodes.iter().find(|node| node.id == id).map(|node| node.name.clone())),
            "implementation": implementation,
        }));
    }
    let instances = open_block_manifest(graph)["instances"].clone();
    format!(
        "// Generated from AXL Semantic Graph IR. Do not edit.\n\nexport const axlSlots = {} as const;\n\nexport const axlInstances = {} as const;\n",
        serde_json::to_string_pretty(&slots).expect("slot registry is JSON serializable"),
        serde_json::to_string_pretty(&instances).expect("instance registry is JSON serializable")
    )
}

fn react_layout_for_path(path: &str) -> &'static str {
    let normalized = if path.is_empty() { "/" } else { path };
    if matches!(
        normalized,
        "/" | "/login" | "/register" | "/password-dimenticata" | "/reimposta-password"
    ) {
        "GuestLayout"
    } else if normalized.starts_with("/admin") {
        "AdminLayout"
    } else {
        "AppLayout"
    }
}

pub fn react_routes(graph: &GraphIr) -> String {
    let manifest = ui::ui_manifest(graph);
    let mut routes = Vec::new();
    if let Some(uis) = manifest.get("uis").and_then(|value| value.as_array()) {
        for ui in uis {
            let ui_name = ui
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if let Some(pages) = ui.get("pages").and_then(|value| value.as_array()) {
                for page in pages {
                    let path = page
                        .get("path")
                        .and_then(|value| value.as_str())
                        .unwrap_or("/");
                    routes.push(json!({
                        "kind": "page",
                        "ui": ui_name,
                        "path": path,
                        "layout": react_layout_for_path(path),
                        "flow": page.get("flow"),
                        "input": page.get("input"),
                        "output": page.get("output"),
                        "input_source": page.get("input_source"),
                        "demo": path.contains("/demo"),
                    }));
                }
            }
            if let Some(forms) = ui.get("forms").and_then(|value| value.as_array()) {
                for form in forms {
                    let path = form
                        .get("path")
                        .and_then(|value| value.as_str())
                        .unwrap_or("/");
                    routes.push(json!({
                        "kind": "form",
                        "ui": ui_name,
                        "path": path,
                        "layout": react_layout_for_path(path),
                        "entity": form.get("entity"),
                        "flow": form.get("flow"),
                        "submit": form.get("submit"),
                        "redirect": form.get("redirect"),
                        "demo": false,
                    }));
                }
            }
        }
    }
    format!(
        r#"// Generated from AXL Semantic Graph IR. Do not edit.
// Protocol: axl-ui/1 → React Router route table.

export type AxlLayout = "GuestLayout" | "AppLayout" | "AdminLayout";

export type AxlRoute = {{
  kind: "page" | "form";
  ui: string;
  path: string;
  layout: AxlLayout;
  flow?: string | null;
  input?: string | null;
  output?: string | null;
  entity?: string | null;
  submit?: string | null;
  redirect?: string | null;
  input_source?: string | null;
  demo: boolean;
}};

export const axlApp = "{app}" as const;
export const axlUiProtocol = "axl-ui/1" as const;
export const axlRoutes = {routes} as const satisfies readonly AxlRoute[];

export const axlProductionRoutes = axlRoutes.filter((route) => !route.demo);
"#,
        app = graph.app,
        routes = serde_json::to_string_pretty(&routes).expect("routes are JSON serializable")
    )
}

pub fn react_layouts(graph: &GraphIr) -> String {
    format!(
        r#"// Generated from AXL Semantic Graph IR. Do not edit.
// Layout slots for axl-ui/1. Host app provides concrete components.

import type {{ AxlLayout }} from "./axl_routes";

export type AxlLayoutProps = {{
  app: string;
  path: string;
  children: unknown;
}};

export type AxlLayoutComponent = (props: AxlLayoutProps) => unknown;

/** Registry keys that a React host must bind. */
export const axlLayoutSlots: Record<AxlLayout, string> = {{
  GuestLayout: "axl::ui::GuestLayout",
  AppLayout: "axl::ui::AppLayout",
  AdminLayout: "axl::ui::AdminLayout",
}};

export const axlDefaultApp = "{app}" as const;
"#,
        app = graph.app
    )
}

pub fn react_registry(graph: &GraphIr) -> String {
    let mut components = Vec::new();
    for node in graph.nodes.iter().filter(|node| node.kind == "page") {
        let path = node.metadata.get("path").cloned().unwrap_or_default();
        let name = path
            .trim_matches('/')
            .replace('/', "_")
            .replace(['{', '}'], "");
        let name = if name.is_empty() {
            "HomePage".into()
        } else {
            format!(
                "{}Page",
                name.split('_')
                    .map(|part| {
                        let mut chars = part.chars();
                        match chars.next() {
                            Some(first) => {
                                format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                            }
                            None => String::new(),
                        }
                    })
                    .collect::<String>()
            )
        };
        components.push(json!({
            "kind": "page",
            "name": name,
            "path": path,
            "flow": node.metadata.get("flow"),
            "layout": react_layout_for_path(&path),
            "slot": "data.table",
        }));
    }
    for node in graph.nodes.iter().filter(|node| node.kind == "form") {
        let path = node.metadata.get("path").cloned().unwrap_or_default();
        let entity = node.metadata.get("entity").cloned().unwrap_or_default();
        components.push(json!({
            "kind": "form",
            "name": format!("{entity}Form"),
            "path": path,
            "entity": entity,
            "submit": node.metadata.get("submit"),
            "layout": react_layout_for_path(&path),
            "slot": "data.table",
        }));
    }
    for node in graph.nodes.iter().filter(|node| node.kind == "ui_drawer") {
        let path = node.metadata.get("path").cloned().unwrap_or_default();
        components.push(json!({
            "kind": "drawer",
            "name": "DrawerOverlay",
            "path": path,
            "flow": node.metadata.get("flow"),
            "slot": "overlay.drawer",
        }));
    }
    for node in graph.nodes.iter().filter(|node| node.kind == "ui_modal") {
        let path = node.metadata.get("path").cloned().unwrap_or_default();
        components.push(json!({
            "kind": "modal",
            "name": "ModalOverlay",
            "path": path,
            "flow": node.metadata.get("flow"),
            "slot": "overlay.modal",
        }));
    }
    for node in graph.nodes.iter().filter(|node| node.kind == "ui_slot") {
        components.push(json!({
            "kind": "slot",
            "name": node.name,
            "component": node.metadata.get("component"),
            "slot": node.name,
        }));
    }
    for kit in [
        "kpi.card",
        "chart.bar",
        "data.table",
        "overlay.drawer",
        "overlay.modal",
        "shell.sidebar",
        "shell.bottomNav",
        "state.empty",
        "state.error",
        "state.loading",
    ] {
        if !components.iter().any(|entry| {
            entry
                .get("slot")
                .and_then(|value| value.as_str())
                .is_some_and(|value| value == kit)
                && entry.get("kind").and_then(|value| value.as_str()) == Some("slot")
        }) {
            let default_name = kit
                .split('.')
                .map(|part| {
                    let mut chars = part.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                })
                .collect::<String>();
            components.push(json!({
                "kind": "slot",
                "name": kit,
                "component": format!("Default{default_name}"),
                "slot": kit,
            }));
        }
    }
    components.sort_by(|left, right| {
        left.get("name")
            .and_then(|value| value.as_str())
            .cmp(&right.get("name").and_then(|value| value.as_str()))
    });
    format!(
        r#"// Generated from AXL Semantic Graph IR. Do not edit.
// Component registry for axl-ui/1 hosts (LoginForm, DataTable, AdminShell, …).

export const axlComponentRegistry = {components} as const;

export function axlComponentForPath(path: string) {{
  return axlComponentRegistry.find((entry) => entry.path === path);
}}

export function axlSlotComponent(slot: string) {{
  return axlComponentRegistry.find((entry) => entry.kind === "slot" && entry.slot === slot);
}}
"#,
        components =
            serde_json::to_string_pretty(&components).expect("registry is JSON serializable")
    )
}

pub fn open_block_manifest(graph: &GraphIr) -> serde_json::Value {
    let provider_kinds = ["input", "slot", "hook", "action", "policy"];
    let blocks = nodes(graph, "blueprint")
        .into_iter()
        .map(|blueprint| {
            let surfaces = graph
                .nodes
                .iter()
                .filter(|node| {
                    parent(graph, &node.id).is_some_and(|owner| owner.id == blueprint.id)
                })
                .map(|surface| {
                    let provider = provider_for(graph, &surface.id);
                    let provider_name = provider.as_ref().and_then(|id| {
                        graph
                            .nodes
                            .iter()
                            .find(|node| node.id == *id)
                            .map(|node| node.name.clone())
                    });
                    json!({
                        "name": surface.name,
                        "kind": surface.kind,
                        "type": surface.type_name,
                        "default": surface.metadata.get("default"),
                        "provider": provider_name,
                        "accepts_provider": provider_kinds.contains(&surface.kind.as_str()),
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "name": blueprint.name,
                "open_surface_count": surfaces.iter().filter(|surface| {
                    matches!(
                        surface.get("kind").and_then(serde_json::Value::as_str),
                        Some("input" | "slot" | "hook" | "parameter" | "action" | "policy")
                    )
                }).count(),
                "surfaces": surfaces,
                "contracts": graph.contracts.iter()
                    .filter(|contract| contract.owner == blueprint.id)
                    .collect::<Vec<_>>(),
                "effects": grants_for(&graph.effects, &blueprint.id),
                "capabilities": grants_for(&graph.capabilities, &blueprint.id),
            })
        })
        .collect::<Vec<_>>();
    let instances = nodes(graph, "instance")
        .into_iter()
        .map(|instance| {
            let settings = children(graph, &instance.id, "setting")
                .into_iter()
                .map(|setting| {
                    json!({
                        "name": setting.name,
                        "type": setting.type_name,
                        "value": setting.metadata.get("value"),
                    })
                })
                .collect::<Vec<_>>();
            let overrides = children(graph, &instance.id, "override")
                .into_iter()
                .map(|surface| {
                    let provider = provider_for(graph, &surface.id).and_then(|id| {
                        graph
                            .nodes
                            .iter()
                            .find(|node| node.id == id)
                            .map(|node| node.name.clone())
                    });
                    json!({
                        "name": surface.name,
                        "type": surface.type_name,
                        "provider": provider,
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "name": instance.name,
                "blueprint": instance.type_name,
                "settings": settings,
                "overrides": overrides,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema": graph.schema,
        "app": graph.app,
        "protocol": "axl-open-block/2",
        "blocks": blocks,
        "instances": instances,
    })
}

pub fn flow_manifest(graph: &GraphIr) -> serde_json::Value {
    let flows = nodes(graph, "flow")
        .into_iter()
        .map(|flow| {
            let (input, output) = flow
                .type_name
                .as_deref()
                .and_then(|value| value.split_once("->"))
                .unwrap_or(("", ""));
            let mut statements = children(graph, &flow.id, "let")
                .into_iter()
                .chain(children(graph, &flow.id, "require"))
                .chain(children(graph, &flow.id, "call"))
                .chain(children(graph, &flow.id, "attempt"))
                .chain(children(graph, &flow.id, "make"))
                .chain(children(graph, &flow.id, "fold"))
                .chain(children(graph, &flow.id, "run"))
                .chain(children(graph, &flow.id, "match"))
                .chain(children(graph, &flow.id, "map"))
                .chain(children(graph, &flow.id, "filter"))
                .chain(children(graph, &flow.id, "sort"))
                .chain(children(graph, &flow.id, "group"))
                .chain(children(graph, &flow.id, "parallel"))
                .chain(children(graph, &flow.id, "race"))
                .chain(children(graph, &flow.id, "emit"))
                .chain(children(graph, &flow.id, "enqueue"))
                .chain(children(graph, &flow.id, "return"))
                .collect::<Vec<_>>();
            statements.sort_by_key(|statement| {
                statement
                    .metadata
                    .get("order")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX)
            });
            let dependencies = children(graph, &flow.id, "input")
                .into_iter()
                .map(|dependency| {
                    let provider = provider_for(graph, &dependency.id).and_then(|id| {
                        graph
                            .nodes
                            .iter()
                            .find(|node| node.id == id)
                            .map(|node| node.name.clone())
                    });
                    json!({
                        "name": dependency.name,
                        "capacity": dependency.type_name,
                        "provider": provider,
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "name": flow.name,
                "input": input,
                "output": output,
                "dependencies": dependencies,
                "statements": statements.into_iter().map(|statement| {
                    let fields = children(graph, &statement.id, "assign")
                        .into_iter()
                        .map(|field| json!({
                            "name": field.name,
                            "expression": field.metadata.get("expression"),
                        }))
                        .collect::<Vec<_>>();
                    let cases = children(graph, &statement.id, "case")
                        .into_iter()
                        .map(|case| json!({
                            "variant": case.name,
                            "expression": case.metadata.get("expression"),
                        }))
                        .collect::<Vec<_>>();
                    json!({
                        "kind": statement.kind,
                        "name": statement.name,
                        "expression": statement.metadata.get("expression"),
                        "message": statement.metadata.get("message"),
                        "dependency": statement.metadata.get("dependency"),
                        "operation": statement.metadata.get("operation"),
                        "argument": statement.metadata.get("argument"),
                        "propagate": statement.metadata.get("propagate")
                            .and_then(|value| value.parse::<bool>().ok()),
                        "type": statement.type_name,
                        "fields": fields,
                        "collection": statement.metadata.get("collection"),
                        "initial": statement.metadata.get("initial"),
                        "item": statement.metadata.get("item"),
                        "update": statement.metadata.get("update"),
                        "flow": statement.metadata.get("flow"),
                        "subject": statement.metadata.get("subject"),
                        "cases": cases,
                        "predicate": statement.metadata.get("predicate"),
                        "key": statement.metadata.get("key"),
                        "direction": statement.metadata.get("direction"),
                        "retry": statement.metadata.get("retry")
                            .and_then(|value| value.parse::<u32>().ok()),
                        "timeout_ms": statement.metadata.get("timeout_ms")
                            .and_then(|value| value.parse::<u64>().ok()),
                        "event": statement.metadata.get("event"),
                        "job": statement.metadata.get("job"),
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema": graph.schema,
        "app": graph.app,
        "runtime": "axl-flow/2",
        "flows": flows,
    })
}

pub fn http_manifest(graph: &GraphIr) -> serde_json::Value {
    let apis = nodes(graph, "api")
        .into_iter()
        .map(|api| {
            let auth = children(graph, &api.id, "auth")
                .into_iter()
                .next()
                .map(|auth| {
                    json!({
                        "scheme": auth.name,
                        "capacity": auth.type_name,
                        "provider": auth.metadata.get("provider"),
                    })
                });
            let mut middlewares = children(graph, &api.id, "middleware");
            middlewares.sort_by_key(|middleware| {
                middleware
                    .metadata
                    .get("order")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX)
            });
            let mut routes = children(graph, &api.id, "route");
            routes.sort_by_key(|route| {
                route
                    .metadata
                    .get("order")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX)
            });
            json!({
                "name": api.name,
                "middlewares": middlewares.into_iter().map(|middleware| json!({
                    "phase": middleware.metadata.get("phase").cloned().unwrap_or_else(|| middleware.name.clone()),
                    "capacity": middleware.type_name,
                    "provider": middleware.metadata.get("provider"),
                })).collect::<Vec<_>>(),
                "auth": auth,
                "routes": routes.into_iter().map(|route| {
                    let (input, output) = route.type_name.as_deref()
                        .and_then(|value| value.split_once("->"))
                        .unwrap_or(("", ""));
                    let mut bindings = children(graph, &route.id, "request_binding");
                    bindings.sort_by_key(|binding| binding.metadata.get("order")
                        .and_then(|value| value.parse::<usize>().ok())
                        .unwrap_or(usize::MAX));
                    let mut guards = children(graph, &route.id, "route_guard");
                    guards.sort_by_key(|guard| guard.metadata.get("order")
                        .and_then(|value| value.parse::<usize>().ok())
                        .unwrap_or(usize::MAX));
                    json!({
                        "method": route.metadata.get("method"),
                        "path": route.metadata.get("path"),
                        "input": input,
                        "output": output,
                        "flow": route.metadata.get("flow"),
                        "input_source": route.metadata.get("input_source"),
                        "input_name": route.metadata.get("input_name"),
                        "bindings": bindings.into_iter().map(|binding| json!({
                            "target": (binding.name != "$").then_some(&binding.name),
                            "source": binding.metadata.get("source"),
                            "name": binding.metadata.get("name"),
                        })).collect::<Vec<_>>(),
                        "access": route.metadata.get("access"),
                        "guards": guards.into_iter().map(|guard| json!({
                            "kind": guard.metadata.get("kind"),
                            "flow": guard.metadata.get("flow"),
                            "param": guard.metadata.get("param"),
                            "source": guard.metadata.get("source"),
                            "name": guard.metadata.get("name"),
                        })).collect::<Vec<_>>(),
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema": graph.schema,
        "app": graph.app,
        "protocol": "axl-http/1",
        "apis": apis,
    })
}

pub fn sql_schema(graph: &GraphIr) -> String {
    let mut output = vec!["-- Generated from AXL Semantic Graph IR. Do not edit.".to_string()];
    for entity in nodes(graph, "entity") {
        output.push(String::new());
        output.push(format!(
            "CREATE TABLE IF NOT EXISTS {} (",
            table_name(&entity.name)
        ));
        let fields = children(graph, &entity.id, "field");
        for (index, field) in fields.iter().enumerate() {
            let qualifiers = field
                .metadata
                .get("qualifiers")
                .map(|value| value.split(',').collect::<Vec<_>>())
                .unwrap_or_default();
            let mut line = format!(
                "  {} {}",
                sql_identifier(&field.name),
                sql_type(field.type_name.as_deref().unwrap_or("text"))
            );
            if qualifiers.contains(&"key") {
                line.push_str(" PRIMARY KEY");
            }
            if qualifiers.contains(&"required") {
                line.push_str(" NOT NULL");
            }
            if qualifiers.contains(&"unique") {
                line.push_str(" UNIQUE");
            }
            if index + 1 != fields.len() {
                line.push(',');
            }
            output.push(line);
        }
        output.push(");".into());
    }
    output.push(String::new());
    output.join("\n")
}

fn target_manifest(graph: &GraphIr) -> serde_json::Value {
    json!({
        "schema": graph.schema,
        "app": graph.app,
        "targets": {
            "rust": "rust/axl_contracts.rs",
            "react": "react/axl_slots.ts",
            "react_routes": "react/axl_routes.tsx",
            "react_layouts": "react/axl_layouts.tsx",
            "react_registry": "react/axl_registry.ts",
            "sql": "sql/schema.sql",
            "agents": "agents/agents.json",
            "blocks": "blocks/open-blocks.json",
            "flows": "flows/flows.json",
            "http": "http/routes.json",
            "ui": "ui/pages.json",
            "providers": "providers/providers.json"
        },
        "counts": {
            "nodes": graph.nodes.len(),
            "edges": graph.edges.len(),
            "contracts": graph.contracts.len(),
            "effects": graph.effects.len(),
            "capabilities": graph.capabilities.len()
        }
    })
}

fn agent_manifest(graph: &GraphIr) -> serde_json::Value {
    let agents = nodes(graph, "agent")
        .into_iter()
        .map(|agent| {
            json!({
                "name": agent.name,
                "beliefs": child_names(graph, &agent.id, "belief"),
                "goals": child_names(graph, &agent.id, "goal"),
                "plans": child_names(graph, &agent.id, "plan"),
                "effects": grants_for(&graph.effects, &agent.id),
                "capabilities": grants_for(&graph.capabilities, &agent.id)
            })
        })
        .collect::<Vec<_>>();
    json!({ "agents": agents })
}

fn nodes<'a>(graph: &'a GraphIr, kind: &str) -> Vec<&'a GraphNode> {
    graph
        .nodes
        .iter()
        .filter(|node| node.kind == kind)
        .collect()
}

fn children<'a>(graph: &'a GraphIr, owner: &str, kind: &str) -> Vec<&'a GraphNode> {
    let by_id = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect::<BTreeMap<_, _>>();
    graph
        .edges
        .iter()
        .filter(|edge| edge.kind == "owns" && edge.from == owner)
        .filter_map(|edge| by_id.get(edge.to.as_str()).copied())
        .filter(|node| node.kind == kind)
        .collect()
}

fn child_names(graph: &GraphIr, owner: &str, kind: &str) -> Vec<String> {
    children(graph, owner, kind)
        .into_iter()
        .map(|node| node.name.clone())
        .collect()
}

fn parent<'a>(graph: &'a GraphIr, child: &str) -> Option<&'a GraphNode> {
    let edge = graph
        .edges
        .iter()
        .find(|edge| edge.kind == "owns" && edge.to == child)?;
    graph.nodes.iter().find(|node| node.id == edge.from)
}

fn provider_for(graph: &GraphIr, port: &str) -> Option<String> {
    graph
        .edges
        .iter()
        .find(|edge| edge.from == port && matches!(edge.kind.as_str(), "bind" | "default"))
        .map(|edge| edge.to.clone())
}

fn grants_for(grants: &[super::ir::GraphGrant], owner: &str) -> Vec<String> {
    grants
        .iter()
        .filter(|grant| grant.owner == owner)
        .map(|grant| grant.name.clone())
        .collect()
}

fn rust_type(value: &str) -> String {
    if let Some(inner) = generic(value, "Result") {
        return format!("Result<{}, String>", rust_type(inner));
    }
    if let Some(inner) = generic(value, "Option") {
        return format!("Option<{}>", rust_type(inner));
    }
    if let Some(inner) = generic(value, "List") {
        return format!("Vec<{}>", rust_type(inner));
    }
    match value {
        "unit" => "()".into(),
        "bool" => "bool".into(),
        "int" => "i64".into(),
        "float" => "f64".into(),
        "money" => "i64".into(),
        "text" | "string" | "email" | "uuid" | "datetime" | "duration" => "String".into(),
        "bytes" => "Vec<u8>".into(),
        "UI" => "String".into(),
        other => other.to_string(),
    }
}

fn sql_type(value: &str) -> &'static str {
    match value {
        "bool" => "BOOLEAN",
        "int" | "money" => "INTEGER",
        "float" => "REAL",
        "bytes" => "BLOB",
        _ => "TEXT",
    }
}

fn generic<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    value
        .strip_prefix(name)?
        .strip_prefix('<')?
        .strip_suffix('>')
}

fn table_name(value: &str) -> String {
    format!("{}s", snake_case(value))
}

fn snake_case(value: &str) -> String {
    let mut output = String::new();
    for (index, character) in value.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                output.push('_');
            }
            output.push(character.to_ascii_lowercase());
        } else {
            output.push(character);
        }
    }
    output
}

fn rust_identifier(value: &str) -> String {
    value.replace(['-', '.'], "_")
}

fn rust_variant(value: &str) -> String {
    value
        .split(['-', '_', '.'])
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            let mut characters = segment.chars();
            match characters.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + characters.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn sql_identifier(value: &str) -> String {
    rust_identifier(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::next::compile_source;

    const SOURCE: &str = r#"axl 4
app Demo
enum CustomerStatus
  active
  inactive
entity Customer
  id: uuid key
  email: email required unique
  status: CustomerStatus required
capacity CustomerStore
  op save Customer -> Result<Customer>
capacity CustomerRow
  op render Customer -> UI
skill SqliteCustomers provides CustomerStore
  native rust crm::sqlite
  config path: text = "./demo.db"
skill DefaultRow provides CustomerRow
  native react crm::DefaultRow
skill CompactRow provides CustomerRow
  native react crm::CompactRow
blueprint CRM
  param page_size: int = 25
  state selected: Option<Customer>
  event customer.selected: Customer
  error load.failed: text
  in store: CustomerStore
  slot table.row: CustomerRow = DefaultRow
  use store = SqliteCustomers
instance CompactCRM of CRM
  set page_size = 10
  use table.row = CompactRow
agent Sales
  goal qualify
  plan automatic
flow Identity Customer -> Customer
  return input
flow Save Customer -> Result<Customer>
  in store: CustomerStore = SqliteCustomers
  call saved = store.save(input)?
  return saved
api DemoApi
  post /customers Customer -> Customer = Identity
    public
"#;

    #[test]
    fn emits_target_contracts_from_one_graph() {
        let graph = compile_source(SOURCE).unwrap().graph;
        let rust = rust_contracts(&graph);
        let react = react_slots(&graph);
        let sql = sql_schema(&graph);
        let blocks = open_block_manifest(&graph);
        let flows = flow_manifest(&graph);
        let http = http_manifest(&graph);
        let providers = provider_manifest(&graph);
        assert!(rust.contains("pub enum CustomerStatus"));
        assert!(rust.contains("Active,"));
        assert!(rust.contains("pub trait CustomerStore"));
        assert!(rust.contains("Result<Customer, String>"));
        assert!(react.contains("crm::DefaultRow"));
        assert!(react.contains("axlInstances"));
        assert!(react.contains("CompactRow"));
        let routes = react_routes(&graph);
        assert!(routes.contains("axlRoutes"));
        assert!(routes.contains("axl-ui/1"));
        let layouts = react_layouts(&graph);
        assert!(layouts.contains("GuestLayout"));
        assert!(layouts.contains("AppLayout"));
        let registry = react_registry(&graph);
        assert!(registry.contains("axlComponentRegistry"));
        assert!(sql.contains("CREATE TABLE IF NOT EXISTS customers"));
        assert!(sql.contains("email TEXT NOT NULL UNIQUE"));
        assert_eq!(blocks["protocol"], "axl-open-block/2");
        assert_eq!(blocks["blocks"][0]["name"], "CRM");
        assert_eq!(blocks["blocks"][0]["open_surface_count"], 3);
        assert!(
            blocks["blocks"][0]["surfaces"]
                .as_array()
                .is_some_and(|surfaces| surfaces.iter().any(|surface| {
                    surface["kind"] == "parameter" && surface["default"] == "25"
                }))
        );
        assert_eq!(blocks["instances"][0]["name"], "CompactCRM");
        assert_eq!(blocks["instances"][0]["blueprint"], "CRM");
        assert_eq!(blocks["instances"][0]["settings"][0]["value"], "10");
        assert_eq!(
            blocks["instances"][0]["overrides"][0]["provider"],
            "CompactRow"
        );
        assert_eq!(flows["runtime"], "axl-flow/2");
        assert_eq!(flows["flows"][0]["name"], "Identity");
        assert_eq!(flows["flows"][0]["statements"][0]["kind"], "return");
        let save = flows["flows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|flow| flow["name"] == "Save")
            .unwrap();
        assert_eq!(save["dependencies"][0]["provider"], "SqliteCustomers");
        assert_eq!(save["statements"][0]["kind"], "call");
        assert_eq!(save["statements"][0]["operation"], "save");
        assert_eq!(save["statements"][0]["propagate"], true);
        assert_eq!(http["protocol"], "axl-http/1");
        assert_eq!(http["apis"][0]["routes"][0]["path"], "/customers");
        assert_eq!(http["apis"][0]["routes"][0]["flow"], "Identity");
        let sqlite = providers["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|provider| provider["name"] == "SqliteCustomers")
            .unwrap();
        assert_eq!(providers["protocol"], "axl-provider/1");
        assert_eq!(sqlite["config"][0]["name"], "path");
        assert_eq!(sqlite["config"][0]["value"], "./demo.db");
    }
}
