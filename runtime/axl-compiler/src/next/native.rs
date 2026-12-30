//! Registry of the native implementations shipped with the runtime.
//!
//! The analyzer uses it to reject unknown `axl::*` symbols and skills whose
//! declared effects do not cover what the native code really does.

/// Every `native rust axl::*` symbol the built-in runtime can execute.
pub const RUST_SYMBOLS: &[&str] = &[
    "axl::store::memory",
    "axl::store::sqlite",
    "axl::store::postgres",
    "axl::store::mysql",
    "axl::store::document",
    "axl::tx::memory",
    "axl::tx::sqlite",
    "axl::tx::postgres",
    "axl::tx::mysql",
    "axl::tx::document",
    "axl::migrate::memory",
    "axl::migrate::sqlite",
    "axl::migrate::postgres",
    "axl::migrate::mysql",
    "axl::migrate::document",
    "axl::auth::bearer",
    "axl::auth::jwt",
    "axl::auth::jwt_sign",
    "axl::auth::jwt_decode",
    "axl::auth::oauth",
    "axl::auth::password",
    "axl::middleware::header_gate",
    "axl::middleware::response_headers",
    "axl::middleware::cors",
    "axl::middleware::rate_limit",
    "axl::event::log",
    "axl::job::memory",
    "axl::job::sqlite",
    "axl::cache::memory",
    "axl::cache::sqlite",
    "axl::telemetry::logger",
    "axl::email::memory",
    "axl::pdf::memory",
    "axl::telemetry::metrics",
    "axl::telemetry::tracer",
];

/// `axl::foundation::*` names contract-only skills in the block catalog.
const CONTRACT_ONLY_PREFIX: &str = "axl::foundation::";

pub fn is_unknown_symbol(symbol: &str) -> bool {
    symbol.starts_with("axl::")
        && !symbol.starts_with(CONTRACT_ONLY_PREFIX)
        && !RUST_SYMBOLS.contains(&symbol)
}

/// Effect a skill must declare before its native store may run `operation`.
pub fn required_effect(symbol: &str, operation: &str) -> Option<&'static str> {
    if !symbol.starts_with("axl::store::") {
        return None;
    }
    match operation {
        "save" | "delete" => Some("db.write"),
        "find" | "find_by" | "list" | "query" => Some("db.read"),
        _ => None,
    }
}

/// Closest candidate within a small edit distance, for repair suggestions.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).clamp(1, 3);
    candidates
        .into_iter()
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .filter(|(distance, _)| *distance > 0 && *distance <= limit)
        .min()
        .map(|(_, candidate)| candidate)
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right = right.chars().collect::<Vec<_>>();
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    for (row, left_char) in left.chars().enumerate() {
        let mut current = vec![row + 1];
        for (column, right_char) in right.iter().enumerate() {
            let substitution = previous[column] + usize::from(left_char != *right_char);
            current.push(
                substitution
                    .min(previous[column + 1] + 1)
                    .min(current[column] + 1),
            );
        }
        previous = current;
    }
    previous[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_matches_the_runtime_dispatch_table() {
        let source = include_str!("runtime.rs");
        let dispatch = source
            .split("impl ProviderRuntime for BuiltinRuntime {")
            .nth(1)
            .and_then(|value| value.split("implementation => Err").next())
            .unwrap();
        let mut dispatched = dispatch
            .split("\"rust::")
            .skip(1)
            .filter_map(|value| value.split('"').next())
            .collect::<Vec<_>>();
        let mut registered = RUST_SYMBOLS.to_vec();
        dispatched.sort_unstable();
        registered.sort_unstable();
        assert_eq!(dispatched, registered);
    }

    #[test]
    fn suggests_only_close_names() {
        assert_eq!(closest("nomee", ["id", "nome", "email"]), Some("nome"));
        assert_eq!(closest("budget", ["id", "nome", "email"]), None);
    }
}
