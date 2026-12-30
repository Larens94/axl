//! Generic external connectors: `native http` and `native process`.
//!
//! The runtime knows no service. A skill declares how each capacity operation
//! maps onto a request; the compiler checks the mapping and the runtime sends
//! only what is declared and accepts only declared, validated fields.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::analyzer::{check_declared_effects, edge, generic_inner, node, with_suggestion};
use super::ast::*;
use super::diagnostic::{Diagnostic, SourceSpan};
use super::ir::GraphIr;
use super::runtime::ProviderCall;

/// Reserved config key carrying the declared request of the called operation.
pub const REQUEST_CONFIG: &str = "$request";

const DEFAULT_TIMEOUT_MS: u64 = 10_000;
const MAX_RESPONSE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_ERROR_CHARS: usize = 300;

pub fn is_external(implementation: &str) -> bool {
    implementation.starts_with("http::") || implementation.starts_with("process::")
}

// ---------------------------------------------------------------------------
// Mapping values
// ---------------------------------------------------------------------------

/// `config.key`, `input`, `input.a.b`, `body.items.0.id`.
#[derive(Debug, Clone, PartialEq)]
struct Reference {
    root: String,
    path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Text(String),
    Reference(Reference),
}

#[derive(Debug, Clone, PartialEq)]
enum MappedValue {
    Literal(Value),
    Reference(Reference),
    Template(Vec<Piece>),
}

impl MappedValue {
    fn references(&self) -> Vec<&Reference> {
        match self {
            Self::Literal(_) => Vec::new(),
            Self::Reference(reference) => vec![reference],
            Self::Template(pieces) => pieces
                .iter()
                .filter_map(|piece| match piece {
                    Piece::Reference(reference) => Some(reference),
                    Piece::Text(_) => None,
                })
                .collect(),
        }
    }
}

fn parse_reference(value: &str) -> Option<Reference> {
    let mut parts = value.split('.').map(str::to_string);
    let root = parts.next()?;
    let path = parts.collect::<Vec<_>>();
    let valid = matches!(root.as_str(), "config" | "input" | "body")
        && path.iter().all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "_-".contains(character))
        });
    valid.then_some(Reference { root, path })
}

fn parse_template(value: &str) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        let end = start + rest[start..].find('}')?;
        if start > 0 {
            pieces.push(Piece::Text(rest[..start].into()));
        }
        pieces.push(Piece::Reference(parse_reference(&rest[start + 1..end])?));
        rest = &rest[end + 1..];
    }
    if !rest.is_empty() {
        pieces.push(Piece::Text(rest.into()));
    }
    Some(pieces)
}

fn parse_value(value: &str) -> Option<MappedValue> {
    match serde_json::from_str::<Value>(value) {
        Ok(Value::String(text)) if text.contains('{') => {
            parse_template(&text).map(MappedValue::Template)
        }
        Ok(literal @ (Value::String(_) | Value::Number(_) | Value::Bool(_))) => {
            Some(MappedValue::Literal(literal))
        }
        Ok(_) => None,
        Err(_) => parse_reference(value).map(MappedValue::Reference),
    }
}

/// `line_items[0][price][currency]` -> `line_items`, `0`, `price`, `currency`.
fn parse_send_name(name: &str) -> Option<Vec<String>> {
    let (first, mut rest) = name.split_at(name.find('[').unwrap_or(name.len()));
    let mut parts = vec![first.to_string()];
    while !rest.is_empty() {
        let end = rest.find(']')?;
        parts.push(rest.strip_prefix('[')?[..end - 1].to_string());
        rest = &rest[end + 1..];
    }
    parts
        .iter()
        .all(|part| !part.is_empty() && !part.contains(['[', ']', ' ']))
        .then_some(parts)
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

fn is_loopback_url(url: &str) -> bool {
    url.strip_prefix("http://").is_some_and(|rest| {
        let host = rest.split(['/', ':']).next().unwrap_or("");
        matches!(host, "localhost" | "127.0.0.1")
    })
}

fn valid_base_url(url: &str) -> bool {
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    !host.is_empty() && !host.starts_with('/') && !host.contains(['@', '?', '#', ' ', '{'])
}

// ---------------------------------------------------------------------------
// Static checks
// ---------------------------------------------------------------------------

type Declarations<'a> = BTreeMap<&'a str, &'a Declaration>;

fn problem(
    code: &str,
    message: impl Into<String>,
    span: &SourceSpan,
    expected: &str,
    found: impl Into<String>,
) -> Diagnostic {
    Diagnostic::error(code, "connector", message, span.clone()).expected(expected, found)
}

pub(super) fn check(
    skill: &Skill,
    declarations: &Declarations<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let target = skill.native.as_ref().map(|native| native.target.as_str());
    if target != Some("http")
        && let Some(request) = skill.requests.first()
    {
        diagnostics.push(problem(
            "AXL-C901",
            format!(
                "skill '{}' maps requests without an HTTP binding",
                skill.name
            ),
            &request.span,
            "native http \"https://service.example\"",
            target.unwrap_or("no native binding"),
        ));
        return;
    }
    let (Some(native), Some(Declaration::Capacity(capacity))) = (
        &skill.native,
        declarations.get(skill.provides.as_str()).copied(),
    ) else {
        return;
    };
    match native.target.as_str() {
        "process" => {
            for operation in &capacity.operations {
                check_can_fail(skill, operation, &skill.span, diagnostics);
            }
            check_declared_effects(skill, BTreeSet::from(["process.run"]), diagnostics);
        }
        "http" => {
            check_base(skill, native, diagnostics);
            check_requests(skill, capacity, declarations, diagnostics);
        }
        _ => {}
    }
}

/// A remote call can always fail, so its contract has to say so.
fn check_can_fail(
    skill: &Skill,
    operation: &Operation,
    span: &SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if generic_inner(&operation.output, "Result").is_none() {
        diagnostics.push(problem(
            "AXL-C908",
            format!(
                "external operation '{}.{}' can fail but does not return a Result",
                skill.name, operation.name
            ),
            span,
            &format!("Result<{}>", operation.output),
            &operation.output,
        ));
    }
}

fn check_base(skill: &Skill, native: &NativeBinding, diagnostics: &mut Vec<Diagnostic>) {
    let base = match native.symbol.strip_prefix("config.") {
        None => Some(native.symbol.clone()),
        Some(name) => match skill.configs.iter().find(|config| config.name == name) {
            // Chosen by the operator at run time.
            Some(config) if config.env_ref.is_some() => return,
            Some(config) if config.secret_ref.is_none() => {
                serde_json::from_str::<String>(&config.value).ok()
            }
            _ => None,
        },
    };
    let secure = base.as_deref().is_some_and(|base| {
        valid_base_url(base) && (base.starts_with("https://") || is_loopback_url(base))
    });
    if !secure {
        diagnostics.push(problem(
            "AXL-C904",
            format!("skill '{}' has no valid service address", skill.name),
            &native.span,
            "\"https://host\" in quotes, \"http://localhost\", or config.name holding a URL or env(\"NAME\")",
            &native.symbol,
        ));
    }
}

fn check_requests(
    skill: &Skill,
    capacity: &Capacity,
    declarations: &Declarations<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for operation in &capacity.operations {
        if !skill
            .requests
            .iter()
            .any(|request| request.operation == operation.name)
        {
            diagnostics.push(problem(
                "AXL-C901",
                format!(
                    "skill '{}' does not map operation '{}'",
                    skill.name, operation.name
                ),
                &skill.span,
                &format!("request {} <method> /path", operation.name),
                "no request",
            ));
        }
    }
    let mut effects = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for request in &skill.requests {
        match request.method.as_str() {
            "link" => {}
            "get" => {
                effects.insert("net.read");
            }
            _ => {
                effects.insert("net.write");
            }
        }
        let operation = capacity
            .operations
            .iter()
            .find(|operation| operation.name == request.operation);
        let Some(operation) = operation.filter(|_| seen.insert(&request.operation)) else {
            diagnostics.push(with_suggestion(
                problem(
                    "AXL-C902",
                    format!(
                        "request '{}' is duplicated or unknown in capacity '{}'",
                        request.operation, capacity.name
                    ),
                    &request.span,
                    "one request for each capacity operation",
                    &request.operation,
                ),
                &request.operation,
                capacity
                    .operations
                    .iter()
                    .map(|operation| operation.name.as_str()),
            ));
            continue;
        };
        check_request(skill, request, operation, declarations, diagnostics);
    }
    check_declared_effects(skill, effects, diagnostics);
}

fn check_request(
    skill: &Skill,
    request: &ConnectorRequest,
    operation: &Operation,
    declarations: &Declarations<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    check_can_fail(skill, operation, &request.span, diagnostics);
    let context = Context {
        skill,
        operation,
        declarations,
    };
    let output = generic_inner(&operation.output, "Result").unwrap_or(&operation.output);
    let is_link = request.method == "link";
    if is_link && output != "text" {
        diagnostics.push(problem(
            "AXL-C905",
            format!("link '{}' builds a URL", request.operation),
            &request.span,
            "Result<text>",
            &operation.output,
        ));
    }
    match parse_template(&request.path) {
        Some(pieces) => {
            let value = MappedValue::Template(pieces);
            context.check_url_value(&value, true, &request.span, diagnostics);
            // A path may start with a configured path such as {config.token_path}.
            if !request.path.starts_with('/') && !request.path.starts_with("{config.") {
                diagnostics.push(problem(
                    "AXL-C904",
                    "a connector path must be absolute",
                    &request.span,
                    "/path",
                    &request.path,
                ));
            }
        }
        None => diagnostics.push(problem(
            "AXL-C903",
            format!("invalid path template '{}'", request.path),
            &request.span,
            "/path/{input.field}",
            &request.path,
        )),
    }

    let has_body = matches!(request.method.as_str(), "post" | "put" | "patch");
    let mut received = Vec::new();
    for item in &request.items {
        let allowed = match item.kind.as_str() {
            "query" => true,
            "send" => has_body,
            _ => !is_link,
        };
        let valid_name = match item.kind.as_str() {
            "header" => valid_header_name(&item.name),
            "send" if item.name.is_empty() => request.encoding == "json",
            "send" => parse_send_name(&item.name).is_some(),
            _ => true,
        };
        if !allowed || !valid_name {
            diagnostics.push(problem(
                "AXL-C904",
                format!("'{} {}' is not valid in this request", item.kind, item.name),
                &item.span,
                "send only in post|put|patch, valid header and field names, query only in link",
                format!("{} {}", request.method, item.kind),
            ));
            continue;
        }
        let Some(value) = parse_value(&item.value) else {
            diagnostics.push(problem(
                "AXL-C903",
                format!("invalid connector value '{}'", item.value),
                &item.span,
                "config.name | input.field | body.path | literal | \"text {input.field}\"",
                &item.value,
            ));
            continue;
        };
        match item.kind.as_str() {
            "receive" | "fail" => {
                context.check_references(&value, &["body", "input"], false, &item.span, diagnostics)
            }
            "query" => context.check_url_value(&value, false, &item.span, diagnostics),
            "send" => {
                let scalar = request.encoding == "form";
                context.check_references(
                    &value,
                    &["config", "input"],
                    scalar,
                    &item.span,
                    diagnostics,
                )
            }
            _ => context.check_references(
                &value,
                &["config", "input"],
                true,
                &item.span,
                diagnostics,
            ),
        }
        if item.kind == "receive" {
            received.push(item);
        }
    }
    check_received(&context, request, output, &received, diagnostics);

    if operation.idempotent
        && matches!(request.method.as_str(), "post" | "patch")
        && !request
            .items
            .iter()
            .any(|item| item.kind == "header" && item.name.eq_ignore_ascii_case("idempotency-key"))
    {
        diagnostics.push(problem(
            "AXL-C906",
            format!(
                "operation '{}' is declared idempotent but the request can be repeated twice",
                operation.name
            ),
            &request.span,
            "header idempotency-key = input.field, or remove 'idempotent' from the operation",
            format!("{} without an idempotency key", request.method),
        ));
    }
}

fn check_received(
    context: &Context<'_>,
    request: &ConnectorRequest,
    output: &str,
    received: &[&ConnectorItem],
    diagnostics: &mut Vec<Diagnostic>,
) {
    if received.is_empty() {
        return;
    }
    if received.iter().any(|item| item.name.is_empty()) {
        if received.len() > 1 {
            diagnostics.push(problem(
                "AXL-C905",
                "a whole-value receive cannot be combined with named fields",
                &request.span,
                "receive body.path",
                format!("{} receive lines", received.len()),
            ));
        }
        return;
    }
    let Some(Declaration::Entity(entity)) = context.declarations.get(output).copied() else {
        diagnostics.push(problem(
            "AXL-C905",
            format!("'{output}' has no fields to receive"),
            &request.span,
            "receive body.path",
            output,
        ));
        return;
    };
    for item in received {
        if !entity.fields.iter().any(|field| field.name == item.name) {
            diagnostics.push(with_suggestion(
                problem(
                    "AXL-C905",
                    format!("entity '{output}' has no field '{}'", item.name),
                    &item.span,
                    "a declared output field",
                    &item.name,
                ),
                &item.name,
                entity.fields.iter().map(|field| field.name.as_str()),
            ));
        }
    }
    for field in &entity.fields {
        let required = field
            .qualifiers
            .iter()
            .any(|qualifier| matches!(qualifier.as_str(), "required" | "key"));
        if required && !received.iter().any(|item| item.name == field.name) {
            diagnostics.push(problem(
                "AXL-C905",
                format!("required field '{output}.{}' is never received", field.name),
                &request.span,
                &format!("receive {} = body.path", field.name),
                "no mapping",
            ));
        }
    }
}

struct Context<'a> {
    skill: &'a Skill,
    operation: &'a Operation,
    declarations: &'a Declarations<'a>,
}

impl Context<'_> {
    /// URLs end up in logs, proxies and browser history: no secrets there.
    fn check_url_value(
        &self,
        value: &MappedValue,
        path: bool,
        span: &SourceSpan,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        self.check_references(value, &["config", "input"], true, span, diagnostics);
        for reference in value.references() {
            let secret = reference.root == "config"
                && self.skill.configs.iter().any(|config| {
                    config.secret_ref.is_some() && Some(&config.name) == reference.path.first()
                });
            if secret {
                diagnostics.push(problem(
                    "AXL-C907",
                    format!(
                        "secret '{}' would be exposed in a URL",
                        reference.path.join(".")
                    ),
                    span,
                    "auth, header or send",
                    if path { "path" } else { "query" },
                ));
            }
        }
    }

    fn check_references(
        &self,
        value: &MappedValue,
        roots: &[&str],
        scalar_only: bool,
        span: &SourceSpan,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let scalar_only = scalar_only || matches!(value, MappedValue::Template(_));
        for reference in value.references() {
            let found = format!("{}.{}", reference.root, reference.path.join("."));
            if !roots.contains(&reference.root.as_str()) {
                diagnostics.push(problem(
                    "AXL-C903",
                    format!("'{}' is not available here", reference.root),
                    span,
                    &roots.join(" | "),
                    found,
                ));
                continue;
            }
            match reference.root.as_str() {
                "config" => {
                    let name = reference.path.first().map_or("", String::as_str);
                    if reference.path.len() != 1
                        || !self.skill.configs.iter().any(|config| config.name == name)
                    {
                        diagnostics.push(with_suggestion(
                            problem(
                                "AXL-C903",
                                format!("skill '{}' has no config '{name}'", self.skill.name),
                                span,
                                "a declared config",
                                found,
                            ),
                            name,
                            self.skill.configs.iter().map(|config| config.name.as_str()),
                        ));
                    }
                }
                "input" => self.check_input(reference, scalar_only, span, diagnostics),
                _ => {}
            }
        }
    }

    fn check_input(
        &self,
        reference: &Reference,
        scalar_only: bool,
        span: &SourceSpan,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mut type_name = self.operation.input.as_str();
        for part in &reference.path {
            type_name = generic_inner(type_name, "Option").unwrap_or(type_name);
            let Some(Declaration::Entity(entity)) = self.declarations.get(type_name).copied()
            else {
                diagnostics.push(problem(
                    "AXL-C903",
                    format!("'{type_name}' has no field '{part}'"),
                    span,
                    "an entity field",
                    type_name,
                ));
                return;
            };
            let Some(field) = entity.fields.iter().find(|field| &field.name == part) else {
                diagnostics.push(with_suggestion(
                    problem(
                        "AXL-C903",
                        format!("entity '{type_name}' has no field '{part}'"),
                        span,
                        "a declared input field",
                        part,
                    ),
                    part,
                    entity.fields.iter().map(|field| field.name.as_str()),
                ));
                return;
            };
            type_name = &field.type_name;
        }
        let type_name = generic_inner(type_name, "Option").unwrap_or(type_name);
        let structured = type_name.contains('<')
            || type_name == "unit"
            || matches!(
                self.declarations.get(type_name),
                Some(Declaration::Entity(_))
            );
        if scalar_only && structured {
            diagnostics.push(problem(
                "AXL-C903",
                format!("'{type_name}' cannot be written as text here"),
                span,
                "a scalar value",
                type_name,
            ));
        }
    }
}

pub(super) fn lower(skill: &Skill, skill_id: &str, graph: &mut GraphIr) {
    for request in &skill.requests {
        let id = format!("{skill_id}.request.{}", request.operation);
        let mut value = node(&id, "connector_request", &request.operation);
        let items = request
            .items
            .iter()
            .map(|item| json!([item.kind, item.name, item.value]))
            .collect::<Vec<_>>();
        value.metadata.extend([
            ("method".to_string(), request.method.clone()),
            ("path".to_string(), request.path.clone()),
            ("encoding".to_string(), request.encoding.clone()),
            ("items".to_string(), Value::Array(items).to_string()),
        ]);
        graph.nodes.push(value);
        graph.edges.push(edge(skill_id, &id, "owns", None));
    }
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

pub fn invoke(call: ProviderCall<'_>) -> Result<Value, String> {
    let timeout = Duration::from_millis(
        call.config
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_MS),
    );
    match call.implementation.split_once("::") {
        Some(("http", base)) => http_call(base, &call, timeout),
        Some(("process", command)) => process_call(command, &call, timeout),
        _ => Err("connector_not_supported".into()),
    }
}

struct Values<'a> {
    config: &'a BTreeMap<String, Value>,
    input: &'a Value,
    body: &'a Value,
}

impl Values<'_> {
    fn lookup(&self, reference: &Reference) -> Option<Value> {
        let mut path = reference.path.iter();
        let mut value = match reference.root.as_str() {
            "config" => self.config.get(path.next()?)?,
            "input" => self.input,
            _ => self.body,
        };
        for part in path {
            value = match value {
                Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
                other => other.get(part)?,
            };
        }
        (!value.is_null()).then(|| value.clone())
    }

    /// `None` when an optional value is absent, so its line is skipped.
    fn resolve(&self, value: &str) -> Result<Option<Value>, String> {
        match parse_value(value).ok_or_else(|| "connector_invalid_mapping".to_string())? {
            MappedValue::Literal(value) => Ok(Some(value)),
            MappedValue::Reference(reference) => Ok(self.lookup(&reference)),
            MappedValue::Template(pieces) => self
                .render(&pieces, |_, text| Ok(text))
                .map(|text| Some(Value::String(text))),
        }
    }

    fn render(
        &self,
        pieces: &[Piece],
        encode: impl Fn(&Reference, String) -> Result<String, String>,
    ) -> Result<String, String> {
        let mut output = String::new();
        for piece in pieces {
            match piece {
                Piece::Text(text) => output.push_str(text),
                Piece::Reference(reference) => {
                    let text = self
                        .lookup(reference)
                        .as_ref()
                        .and_then(scalar_text)
                        .ok_or_else(|| {
                            format!("connector_missing_value: {}", reference.path.join("."))
                        })?;
                    output.push_str(&encode(reference, text)?);
                }
            }
        }
        Ok(output)
    }
}

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn percent_encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn form_encode(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The operator may point a skill to a test double: `AXL_CONNECT_<Skill>`.
fn base_url(base: &str, call: &ProviderCall<'_>) -> Result<String, String> {
    let url = match (
        std::env::var(format!("AXL_CONNECT_{}", call.provider)),
        base.strip_prefix("config."),
    ) {
        (Ok(url), _) => url,
        (Err(_), Some(name)) => call
            .config
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        (Err(_), None) => base.to_string(),
    };
    valid_base_url(&url)
        .then(|| url.trim_end_matches('/').to_string())
        .ok_or_else(|| "connector_invalid_address".into())
}

fn insert_nested(target: &mut Value, path: &[String], value: Value) {
    let Some((first, rest)) = path.split_first() else {
        *target = value;
        return;
    };
    if let Ok(index) = first.parse::<usize>()
        && (target.is_null() || target.is_array())
        && index < 1000
    {
        if target.is_null() {
            *target = json!([]);
        }
        let items = target.as_array_mut().expect("target is an array");
        while items.len() <= index {
            items.push(Value::Null);
        }
        insert_nested(&mut items[index], rest, value);
        return;
    }
    if !target.is_object() {
        *target = json!({});
    }
    let object = target.as_object_mut().expect("target is an object");
    insert_nested(
        object.entry(first.clone()).or_insert(Value::Null),
        rest,
        value,
    );
}

fn http_call(base: &str, call: &ProviderCall<'_>, timeout: Duration) -> Result<Value, String> {
    let request = call
        .config
        .get(REQUEST_CONFIG)
        .ok_or_else(|| format!("connector_request_missing: {}", call.operation))?;
    let text = |name: &str| request.get(name).and_then(Value::as_str).unwrap_or("");
    let items = serde_json::from_str::<Vec<(String, String, String)>>(text("items"))
        .map_err(|_| "connector_invalid_mapping".to_string())?;
    let items_of = |kind: &'static str| items.iter().filter(move |item| item.0 == kind);
    let values = Values {
        config: &call.config,
        input: &call.input,
        body: &Value::Null,
    };

    let path = parse_template(text("path")).ok_or("connector_invalid_mapping")?;
    let path = values.render(&path, |reference, value| {
        if reference.root == "config" {
            return Ok(value);
        }
        // `.` and `..` survive percent encoding and would change the path.
        if value.is_empty() || value == "." || value == ".." {
            return Err(format!(
                "connector_invalid_path_value: {}",
                reference.path.join(".")
            ));
        }
        Ok(percent_encode(&value))
    })?;
    let mut url = format!("{}{path}", base_url(base, call)?);
    let mut query = Vec::new();
    for (_, name, value) in items_of("query") {
        if let Some(value) = values.resolve(value)?.as_ref().and_then(scalar_text) {
            query.push((name.clone(), value));
        }
    }
    if !query.is_empty() {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&form_encode(&query));
    }
    if text("method") == "link" {
        return Ok(Value::String(url));
    }

    let mut builder = ureq::http::Request::builder()
        .method(text("method").to_ascii_uppercase().as_str())
        .uri(&url)
        .header("accept", "application/json")
        .header("user-agent", "axl-connector/1");
    for (kind, name, value) in items
        .iter()
        .filter(|item| matches!(item.0.as_str(), "auth" | "header"))
    {
        let Some(value) = values.resolve(value)?.as_ref().and_then(scalar_text) else {
            continue;
        };
        builder = match (kind.as_str(), name.as_str()) {
            ("auth", "basic") => {
                use base64::Engine;
                let encoded = base64::engine::general_purpose::STANDARD.encode(value);
                builder.header("authorization", format!("Basic {encoded}"))
            }
            ("auth", _) => builder.header("authorization", format!("Bearer {value}")),
            _ => builder.header(name.as_str(), value),
        };
    }

    let mut form = Vec::new();
    let mut document = Value::Null;
    for (_, name, value) in items_of("send") {
        let Some(value) = values.resolve(value)? else {
            continue;
        };
        if text("encoding") == "form" {
            form.push((name.clone(), scalar_text(&value).unwrap_or_default()));
        } else if name.is_empty() {
            document = value;
        } else {
            let path = parse_send_name(name).ok_or("connector_invalid_mapping")?;
            insert_nested(&mut document, &path, value);
        }
    }
    let body = if items_of("send").next().is_none() {
        Vec::new()
    } else if text("encoding") == "form" {
        builder = builder.header("content-type", "application/x-www-form-urlencoded");
        form_encode(&form).into_bytes()
    } else {
        builder = builder.header("content-type", "application/json");
        document.to_string().into_bytes()
    };
    // Header values with control characters are rejected here.
    let http_request = builder
        .body(body)
        .map_err(|_| "connector_invalid_request".to_string())?;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        // A redirect could carry credentials to an undeclared host.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .into();
    let mut response = agent.run(http_request).map_err(|error| match error {
        ureq::Error::Timeout(_) => "connector_timeout".to_string(),
        _ => "connector_unreachable".to_string(),
    })?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => "connector_timeout".to_string(),
            _ => "connector_invalid_response: unreadable body".to_string(),
        })?;
    let body = serde_json::from_slice::<Value>(&bytes);

    if !(200..300).contains(&status) {
        let detail = body.ok().and_then(|body| {
            let values = Values {
                body: &body,
                ..values
            };
            items_of("fail").find_map(|(_, _, value)| {
                values
                    .resolve(value)
                    .ok()
                    .flatten()
                    .as_ref()
                    .and_then(scalar_text)
            })
        });
        return Err(match detail {
            Some(detail) => format!(
                "connector_http_{status}: {}",
                detail.chars().take(MAX_ERROR_CHARS).collect::<String>()
            ),
            None => format!("connector_http_{status}"),
        });
    }
    let body = match body {
        Ok(body) => body,
        Err(_) if bytes.is_empty() => Value::Null,
        // Only an operation that reads nothing may ignore a non-JSON body.
        Err(_) if items_of("receive").next().is_none() => {
            Value::String(String::from_utf8_lossy(&bytes).into())
        }
        Err(_) => return Err("connector_invalid_response: not JSON".into()),
    };
    let values = Values {
        body: &body,
        ..values
    };
    let mut received = Map::new();
    for (_, name, value) in items_of("receive") {
        let value = values.resolve(value)?;
        if name.is_empty() {
            return value.ok_or_else(|| "connector_invalid_response: missing value".into());
        }
        if let Some(value) = value {
            received.insert(name.clone(), value);
        }
    }
    Ok(if items_of("receive").next().is_some() {
        Value::Object(received)
    } else {
        body
    })
}

/// Variables a connector process inherits. Everything else, other services'
/// secrets included, stays out: configuration arrives on standard input.
const PROCESS_ENVIRONMENT: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
];

fn process_call(
    command: &str,
    call: &ProviderCall<'_>,
    timeout: Duration,
) -> Result<Value, String> {
    let mut parts = command.split_whitespace();
    let program = parts.next().ok_or("connector_invalid_command")?;
    let config = call
        .config
        .iter()
        .filter(|(name, _)| !name.starts_with('$'))
        .collect::<BTreeMap<_, _>>();
    let message = json!({
        "protocol": "axl-connector/1",
        "operation": call.operation,
        "config": config,
        "input": call.input,
    })
    .to_string();
    let mut child = Command::new(program)
        .args(parts)
        .env_clear()
        .envs(
            PROCESS_ENVIRONMENT
                .iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|_| format!("connector_process_unavailable: {program}"))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let stdout = child.stdout.take().expect("stdout is piped");
    std::thread::spawn(move || {
        let _ = stdin.write_all(message.as_bytes());
    });
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let result = stdout.take(MAX_RESPONSE_BYTES).read_to_end(&mut output);
        let _ = sender.send(result.map(|_| output));
    });
    let started = Instant::now();
    let output = receiver.recv_timeout(timeout);
    // The answer is complete: do not wait for a process that lingers.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if output.is_ok() && started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let output = match (output, status) {
        (Ok(Ok(output)), Some(status)) if status.success() => output,
        (_, None) => return Err("connector_timeout".into()),
        _ => return Err("connector_process_failed".into()),
    };
    let mut answer = serde_json::from_slice::<Value>(&output)
        .map_err(|_| "connector_invalid_response: not JSON".to_string())?;
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        return Err(error.chars().take(MAX_ERROR_CHARS).collect());
    }
    answer
        .get_mut("ok")
        .map(Value::take)
        .ok_or_else(|| "connector_invalid_response: expected ok or error".into())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    use serde_json::{Value, json};

    use crate::next::runtime::{BuiltinRuntime, evaluate_flow_with_runtime};
    use crate::next::{compile_source, packed};

    /// One-shot local service: answers each request in turn, reports what it got.
    fn service(answers: Vec<(&'static str, &'static str)>) -> (String, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert_ne!(reader.read_line(&mut head).unwrap(), 0);
                }
                let length = head
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                    .unwrap_or(0);
                let mut content = vec![0; length];
                reader.read_exact(&mut content).unwrap();
                sender
                    .send(head + &String::from_utf8(content).unwrap())
                    .unwrap();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nlocation: http://127.0.0.1:1/\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (address, receiver)
    }

    fn source(address: &str) -> String {
        format!(
            r#"axl 4
app Connector
entity Charge
  id: uuid key
  cents: int required
  note: text optional
entity Paid
  id: text key
  state: text required
  note: text optional
capacity Payments
  op charge Charge -> Result<Paid> idempotent
  op read text -> Result<Paid> idempotent
  op page text -> Result<text> idempotent
skill Remote provides Payments
  native http "{address}"
  config key: text = "k-1"
  config timeout_ms: int = 300
  effect net.read
  effect net.write
  request charge post /v1/charges form
    auth bearer = config.key
    header idempotency-key = input.id
    send amount = input.cents
    send items[0][name] = "Order {{input.id}}"
    send note = input.note
    receive id = body.id
    receive state = body.result.0.state
    fail body.error.message
  request read get /v1/charges/{{input}}
    query expand = "all & more"
    receive id = body.id
    receive state = body.state
  link page /pay
    query next = "https://shop.example/{{input}}?a=b"
flow Pay Charge -> Result<Paid>
  in payments: Payments = Remote
  call paid = payments.charge(input)?
  return paid
flow Read text -> Result<Paid>
  in payments: Payments = Remote
  call paid = payments.read(input)?
  return paid
flow Page text -> Result<text>
  in payments: Payments = Remote
  call url = payments.page(input)?
  return url
"#
        )
    }

    fn run(address: &str, flow: &str, input: Value) -> Value {
        let graph = compile_source(&source(address)).unwrap().graph;
        evaluate_flow_with_runtime(&graph, flow, input, &mut BuiltinRuntime::new().unwrap())
            .unwrap()
    }

    #[test]
    fn sends_the_declared_request_and_keeps_only_declared_fields() {
        let (address, requests) = service(vec![(
            "200 OK",
            r#"{"id":"c1","result":[{"state":"paid"}],"secret":"never"}"#,
        )]);
        let paid = run(&address, "Pay", json!({"id": "o 1&x", "cents": 4990}));
        assert_eq!(paid, json!({"ok": {"id": "c1", "state": "paid"}}));
        let request = requests.recv().unwrap();
        assert!(request.starts_with("POST /v1/charges HTTP/1.1"));
        assert!(request.contains("authorization: Bearer k-1"));
        assert!(request.contains("idempotency-key: o 1&x"));
        // The absent optional `note` is not sent at all.
        assert!(request.ends_with("amount=4990&items%5B0%5D%5Bname%5D=Order%20o%201%26x"));
    }

    #[test]
    fn path_values_cannot_change_the_address() {
        let (address, requests) = service(vec![("200 OK", r#"{"id":"c1","state":"x"}"#)]);
        run(&address, "Read", json!("../admin?x=1#y"));
        assert!(
            requests
                .recv()
                .unwrap()
                .starts_with("GET /v1/charges/..%2Fadmin%3Fx%3D1%23y?expand=all%20%26%20more ")
        );
        for value in ["..", ".", ""] {
            assert_eq!(
                run(&address, "Read", json!(value)),
                json!({"error": "connector_invalid_path_value: "})
            );
        }
    }

    #[test]
    fn every_remote_failure_is_an_ordinary_result_error() {
        let declined = r#"{"error":{"message":"Card declined"}}"#;
        let cases = [
            (
                "402 Payment Required",
                declined,
                "connector_http_402: Card declined",
            ),
            ("500 Internal Server Error", "<html>", "connector_http_500"),
            // Redirects are not followed: they could leak credentials.
            ("302 Found", "", "connector_http_302"),
            ("200 OK", "<html>", "connector_invalid_response: not JSON"),
        ];
        for (status, body, expected) in cases {
            let (address, _requests) = service(vec![(status, body)]);
            let result = run(&address, "Pay", json!({"id": "o1", "cents": 1}));
            assert_eq!(result, json!({"error": expected}));
        }
        let (address, _requests) =
            service(vec![("200 OK", r#"{"id":7,"result":[{"state":"x"}]}"#)]);
        let wrong_type = run(&address, "Pay", json!({"id": "o1", "cents": 1}));
        assert!(
            wrong_type["error"]
                .as_str()
                .unwrap()
                .starts_with("connector_invalid_response")
        );
        assert_eq!(
            run("http://127.0.0.1:1", "Read", json!("a")),
            json!({"error": "connector_unreachable"})
        );
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", silent.local_addr().unwrap());
        assert_eq!(
            run(&address, "Read", json!("a")),
            json!({"error": "connector_timeout"})
        );
    }

    #[test]
    fn header_values_cannot_inject_other_headers() {
        let result = run(
            "http://127.0.0.1:1",
            "Pay",
            json!({"id": "a\r\nx-admin: 1", "cents": 1}),
        );
        assert_eq!(result, json!({"error": "connector_invalid_request"}));
    }

    #[test]
    fn links_encode_values_and_make_no_request() {
        assert_eq!(
            run("https://shop.example", "Page", json!("a b")),
            json!({"ok": "https://shop.example/pay?next=https%3A%2F%2Fshop.example%2Fa%20b%3Fa%3Db"})
        );
    }

    #[test]
    fn connectors_round_trip_through_formatter_and_packed_ir() {
        let compiled = compile_source(&source("https://shop.example")).unwrap();
        let again = compile_source(&compiled.source).unwrap();
        assert_eq!(compiled.graph, again.graph);
        assert_eq!(compiled.source, again.source);
        let decoded = packed::decode(&packed::encode(&compiled.graph).unwrap()).unwrap();
        let mut canonical = compiled.graph.clone();
        canonical.canonicalize();
        assert_eq!(decoded, canonical);
    }

    #[cfg(unix)]
    fn process(command: &str) -> Value {
        let source = format!(
            "axl 4\napp Process\ncapacity Echo\n  op say text -> Result<text>\n\
             skill Local provides Echo\n  native process {command}\n  \
             config timeout_ms: int = 400\n  effect process.run\n\
             flow Say text -> Result<text>\n  in echo: Echo = Local\n  \
             call said = echo.say(input)?\n  return said\n"
        );
        let graph = compile_source(&source).unwrap().graph;
        evaluate_flow_with_runtime(
            &graph,
            "Say",
            json!("; echo injected"),
            &mut BuiltinRuntime::new().unwrap(),
        )
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn processes_answer_fail_and_time_out_as_results() {
        let directory = std::env::temp_dir().join(format!("axl-connector-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let script = |name: &str, body: &str| {
            let path = directory.join(name);
            std::fs::write(&path, body).unwrap();
            format!("sh {}", path.display())
        };
        // Input is data on stdin, never part of a command line.
        let echo = script(
            "echo.sh",
            "read -r line\ncase \"$line\" in *'\"input\":\"; echo injected\"'*) echo '{\"ok\":\"done\"}';; esac",
        );
        assert_eq!(process(&echo), json!({"ok": "done"}));
        // Only the declared variables are inherited (CARGO_* is not one).
        let environment = script(
            "env.sh",
            "echo \"{\\\"ok\\\":\\\"[$CARGO_MANIFEST_DIR]\\\"}\"",
        );
        assert_eq!(process(&environment), json!({"ok": "[]"}));
        let failure = script("fail.sh", "echo '{\"error\":\"refused\"}'");
        assert_eq!(process(&failure), json!({"error": "refused"}));
        assert_eq!(
            process(&script("crash.sh", "exit 3")),
            json!({"error": "connector_process_failed"})
        );
        assert_eq!(
            process(&script("slow.sh", "exec sleep 5")),
            json!({"error": "connector_timeout"})
        );
        assert_eq!(
            process("axl-missing-program"),
            json!({"error": "connector_process_unavailable: axl-missing-program"})
        );
    }
}
