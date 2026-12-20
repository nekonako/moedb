//! Lightweight SQL autocomplete: pure completion engine + schema cache.
//!
//! No LSP, no RPC round-trips on the hot path — completions are computed
//! from an in-memory [`SchemaCache`] that is populated from data the app
//! already fetches (explorer tree loads). Missing metadata (e.g. columns of
//! a table that was never expanded) is fetched lazily in the background via
//! `Effect::LoadSchemaPath`, so the popup stays instant ("sat set") while
//! still being complete and correct.

use std::collections::HashMap;

use crate::database::Node;
use crate::database::node::NodeKind;

/// SQL keywords offered by the completer. Single source of truth — the
/// editor syntax highlighter uses this too.
pub const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "OUTER",
    "CROSS",
    "ON",
    "AS",
    "AND",
    "OR",
    "NOT",
    "IN",
    "IS",
    "NULL",
    "TRUE",
    "FALSE",
    "LIKE",
    "ILIKE",
    "BETWEEN",
    "EXISTS",
    "ORDER",
    "BY",
    "GROUP",
    "HAVING",
    "LIMIT",
    "OFFSET",
    "DISTINCT",
    "UNION",
    "ALL",
    "INTERSECT",
    "EXCEPT",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "RETURNING",
    "CREATE",
    "ALTER",
    "DROP",
    "TABLE",
    "VIEW",
    "MATERIALIZED",
    "INDEX",
    "SCHEMA",
    "DATABASE",
    "TRUNCATE",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
    "WITH",
    "RECURSIVE",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "CAST",
    "ASC",
    "DESC",
    "NULLS",
    "FIRST",
    "LAST",
    "EXPLAIN",
    "ANALYZE",
    "SHOW",
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "COALESCE",
    "NOW",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "DEFAULT",
    "CONSTRAINT",
    "UNIQUE",
    "CHECK",
    "CASCADE",
    "IF",
    "GRANT",
    "REVOKE",
];

/// Keywords that introduce a table reference.
const TABLE_INTRODUCERS: &[&str] = &["FROM", "JOIN", "INTO", "UPDATE", "TABLE", "VIEW"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Keyword,
    Schema,
    Table,
    View,
    Column,
}

impl CompletionKind {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Keyword => "◆",
            Self::Schema => "▦",
            Self::Table => "▤",
            Self::View => "◉",
            Self::Column => "❘",
        }
    }

    /// Lower sorts first in generic (no strong context) mode.
    fn priority(self) -> u8 {
        match self {
            Self::Table | Self::View => 0,
            Self::Column => 1,
            Self::Schema => 2,
            Self::Keyword => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Keyword => "KEYWORD",
            Self::Schema => "SCHEMA",
            Self::Table => "TABLE",
            Self::View => "VIEW",
            Self::Column => "COLUMN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub kind: CompletionKind,
    pub label: String,
    pub detail: String,
    /// Text inserted at the cursor when the item is accepted.
    pub insert: String,
}

#[derive(Debug, Clone, Default)]
pub struct SchemaTable {
    pub name: String,
    pub is_view: bool,
    pub columns: Vec<(String, String)>,
    pub columns_loaded: bool,
}

/// In-memory metadata cache shared by the completer and (indirectly) the
/// explorer. Populated from `ChildrenLoaded` / `ColumnsLoaded` actions.
#[derive(Debug, Clone, Default)]
pub struct SchemaCache {
    pub schemas: Vec<String>,
    pub tables: HashMap<String, Vec<SchemaTable>>,
}

impl SchemaCache {
    /// Refresh the schema list (explorer root load).
    pub fn set_schemas(&mut self, names: Vec<String>) {
        self.schemas = names;
    }

    /// Refresh the table list of one schema, preserving column metadata that
    /// was already fetched for entries that still exist.
    pub fn set_tables(&mut self, schema: &str, tables: Vec<(String, bool /* is_view */)>) {
        let old = self.tables.remove(schema).unwrap_or_default();
        let entries = tables
            .into_iter()
            .map(|(name, is_view)| {
                let prev = old.iter().find(|t| t.name == name);
                SchemaTable {
                    name,
                    is_view,
                    columns: prev.map(|t| t.columns.clone()).unwrap_or_default(),
                    columns_loaded: prev.map(|t| t.columns_loaded).unwrap_or(false),
                }
            })
            .collect();
        self.tables.insert(schema.to_string(), entries);
    }

    /// Attach column metadata to `schema.table`. Returns false when the
    /// table is unknown (stale response or renamed table).
    pub fn set_columns(
        &mut self,
        schema: &str,
        table: &str,
        columns: Vec<(String, String)>,
    ) -> bool {
        let Some(entries) = self.tables.get_mut(schema) else {
            return false;
        };
        let Some(entry) = entries.iter_mut().find(|t| t.name == table) else {
            return false;
        };
        entry.columns = columns;
        entry.columns_loaded = true;
        true
    }

    /// Look up a table by bare name across all schemas.
    /// Returns `(schema, table)`; first match wins when duplicated.
    pub fn find_table(&self, name: &str) -> Option<(&str, &SchemaTable)> {
        for (schema, entries) in &self.tables {
            if let Some(t) = entries.iter().find(|t| t.name == name) {
                return Some((schema, t));
            }
        }
        None
    }

    pub fn table(&self, schema: &str, table: &str) -> Option<&SchemaTable> {
        self.tables.get(schema)?.iter().find(|t| t.name == table)
    }

    pub fn has_schema(&self, schema: &str) -> bool {
        self.schemas.iter().any(|s| s == schema)
    }

    /// Whether the given schema path still needs a DB fetch to be useful:
    /// `[schema]` → tables unknown; `[schema, table]` → columns unknown.
    pub fn needs_fetch(&self, name_path: &[String]) -> bool {
        match name_path.len() {
            1 => !self.tables.contains_key(&name_path[0]),
            2 => self
                .tables
                .get(&name_path[0])
                .and_then(|ts| {
                    ts.iter()
                        .find(|t| t.name.eq_ignore_ascii_case(&name_path[1]))
                })
                .map(|t| !t.columns_loaded)
                .unwrap_or(true),
            _ => false,
        }
    }

    pub fn has_tables(&self, schema: &str) -> bool {
        self.tables
            .get(schema)
            .map(|t| !t.is_empty())
            .unwrap_or(false)
    }

    /// Populate from a browser `children()` response. `name_path` is the
    /// explorer path that produced it: `[]` → schemas, `[schema]` → tables,
    /// `[schema, table]` → columns.
    pub fn populate_from_nodes(&mut self, name_path: &[String], children: &[Node]) {
        match name_path {
            [] => {
                let names = children
                    .iter()
                    .filter(|n| n.kind == NodeKind::Schema)
                    .map(|n| n.name.clone())
                    .collect();
                self.set_schemas(names);
            }
            [schema] => {
                let tables = children
                    .iter()
                    .filter(|n| matches!(n.kind, NodeKind::Table | NodeKind::View))
                    .map(|n| (n.name.clone(), n.kind == NodeKind::View))
                    .collect();
                self.set_tables(schema, tables);
            }
            [schema, table] => {
                let columns: Vec<(String, String)> = children
                    .iter()
                    .filter(|n| n.kind == NodeKind::Column)
                    .map(|n| (n.name.clone(), column_type(n)))
                    .collect();
                if !self.set_columns(schema, table, columns.clone()) {
                    // Table not seen yet (e.g. fetched directly for the
                    // completer without expanding it in the explorer):
                    // register it as a table entry with its columns.
                    let entries = self.tables.entry(schema.to_string()).or_default();
                    if !entries.iter().any(|t| t.name == *table) {
                        entries.push(SchemaTable {
                            name: (*table).to_string(),
                            is_view: false,
                            columns,
                            columns_loaded: true,
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

/// Strip the `PK ` marker the postgres browser puts in column details.
fn column_type(node: &Node) -> String {
    node.detail
        .as_deref()
        .map(|d| d.strip_prefix("PK ").unwrap_or(d).to_string())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct CompletionState {
    pub active: bool,
    pub items: Vec<CompletionItem>,
    pub selected: usize,
    /// Word present when the popup was dismissed with Esc — stops the popup
    /// from instantly re-opening while the user keeps typing the same word.
    pub dismissed_word: Option<String>,
    /// Schema paths whose contents are currently being fetched (dedupe).
    pub fetching: Vec<Vec<String>>,
}

impl CompletionState {
    pub fn visible(&self) -> bool {
        self.active && !self.items.is_empty()
    }

    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.items.get(self.selected)
    }

    /// Wrap-around navigation so the list never "sticks" at the ends.
    pub fn move_selection(&mut self, delta: isize) {
        let len = self.items.len();
        if len == 0 {
            return;
        }
        let cur = self.selected.min(len - 1) as isize;
        self.selected = (cur + delta).rem_euclid(len as isize) as usize;
    }

    pub fn clamp_selection(&mut self) {
        if self.items.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.items.len() {
            self.selected = self.items.len() - 1;
        }
    }

    /// Remember that the current word was dismissed (popup closed via Esc).
    pub fn mark_dismissed(&mut self, word: &str) {
        self.dismissed_word = Some(word.to_string());
    }

    /// A word change clears the dismissal so the popup can re-open.
    pub fn note_word_change(&mut self, word: &str) {
        if self.dismissed_word.as_deref() != Some(word) {
            self.dismissed_word = None;
        }
    }

    pub fn is_fetching(&self, name_path: &[String]) -> bool {
        self.fetching.iter().any(|p| p == name_path)
    }

    pub fn mark_fetching(&mut self, name_path: Vec<String>) {
        if !self.is_fetching(&name_path) {
            self.fetching.push(name_path);
        }
    }

    pub fn clear_fetching(&mut self, name_path: &[String]) {
        self.fetching.retain(|p| p != name_path);
    }
}

#[derive(Debug, Clone, Default)]
pub struct CompletionResult {
    pub items: Vec<CompletionItem>,
    /// Schema path (`[schema]` or `[schema, table]`) whose contents should
    /// be fetched from the database so future completions can use them.
    pub fetch: Option<Vec<String>>,
}

pub const MAX_COMPLETIONS: usize = 30;

/// Trailing identifier-ish word before the cursor, including `.` so
/// `public.us` yields the whole qualified token.
pub fn current_word(text_before_cursor: &str) -> String {
    text_before_cursor
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$' || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Compute completions for the text before the cursor.
pub fn complete(prefix: &str, cache: &SchemaCache) -> CompletionResult {
    if inside_string_or_comment(prefix) {
        return CompletionResult::default();
    }

    let word = current_word(prefix);
    // Empty segments are dropped so a trailing `.` (e.g. `public.`) doesn't
    // masquerade as a qualifier part.
    let parts: Vec<&str> = word.split('.').filter(|p| !p.is_empty()).collect();
    // `foo.` → qualifier [foo], token ""; `pub.fo` → qualifier [pub], token "fo".
    let (qualifiers, token) = if word.ends_with('.') {
        (&parts[..], String::new())
    } else {
        (
            &parts[..parts.len().saturating_sub(1)],
            parts.last().copied().unwrap_or("").to_string(),
        )
    };
    let token_lc = token.to_ascii_lowercase();

    let mut result = CompletionResult::default();

    // ── Qualified contexts: `schema.` / `table.` / `schema.table.` ──
    if !qualifiers.is_empty() {
        let q0 = qualifiers[0];
        let q1 = qualifiers.get(1).copied();

        let (schema, table) = if let Some(table) = q1 {
            // schema.table → columns
            (q0.to_string(), table.to_string())
        } else if let Some((schema, t)) = cache.find_table(q0) {
            // bare table → its columns
            (schema.to_string(), t.name.clone())
        } else {
            // schema → its tables
            let schema = q0.to_string();
            if cache.has_schema(&schema) && cache.has_tables(&schema) {
                let mut tables: Vec<CompletionItem> = cache
                    .tables
                    .get(&schema)
                    .into_iter()
                    .flatten()
                    .flat_map(|t| table_items(&schema, t))
                    .collect();
                tables.extend(keywords_matching(&token_lc));
                result.items = rank(&mut tables, &token_lc, true);
                return result;
            }
            // Schema known but tables not loaded → fetch its table list.
            if cache.has_schema(&schema) {
                result.fetch = Some(vec![schema]);
            }
            result.items = keywords_matching(&token_lc);
            result.items.truncate(MAX_COMPLETIONS);
            return result;
        };

        // Column context for (schema, table).
        if let Some(t) = cache.table(&schema, &table) {
            if t.columns_loaded {
                let mut items: Vec<CompletionItem> = t
                    .columns
                    .iter()
                    .map(|(c, ty)| CompletionItem {
                        kind: CompletionKind::Column,
                        label: c.clone(),
                        detail: ty.clone(),
                        insert: insert_text(c),
                    })
                    .collect();
                items.extend(keywords_matching(&token_lc));
                result.items = rank(&mut items, &token_lc, true);
                return result;
            }
            // Columns not loaded yet → fetch in background, offer keywords now.
            result.fetch = Some(vec![schema, table]);
        } else if cache.find_table(&table).is_some() || cache.has_schema(&schema) {
            // Table registered under another schema or the qualifier is a
            // schema with an unknown table: try fetching.
            result.fetch = Some(vec![schema, table]);
        }
        result.items = keywords_matching(&token_lc);
        result.items.truncate(MAX_COMPLETIONS);
        return result;
    }

    // ── Unqualified: keyword-driven context detection ──
    let preceding = &prefix[..prefix.len() - word.len()];
    let last_word = preceding
        .chars()
        .rev()
        .skip_while(|c| c.is_whitespace() || *c == '.' || *c == ',')
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect::<Vec<_>>();
    let last_word = String::from_iter(last_word.into_iter().rev()).to_ascii_uppercase();

    let table_ctx = TABLE_INTRODUCERS.contains(&last_word.as_str());

    // A known table mentioned earlier in the query (e.g. `FROM users u`)
    // gives us a column context for the rest of the statement.
    let mut column_table: Option<(String, String)> = None;
    if !table_ctx {
        for w in preceding.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if w.is_empty() {
                continue;
            }
            if let Some((schema, t)) = cache.find_table(w) {
                column_table = Some((schema.to_string(), t.name.clone()));
            }
        }
    }

    let mut items: Vec<CompletionItem> = vec![];
    let mut fetch: Option<Vec<String>> = None;

    if table_ctx {
        // FROM / JOIN / INTO / UPDATE → tables & views (all schemas).
        for (schema, entries) in &cache.tables {
            for t in entries {
                items.extend(table_items(schema, t));
            }
        }
        items.extend(schema_items(cache));
    } else if let Some((schema, table)) = &column_table {
        if let Some(t) = cache.table(schema, table) {
            if t.columns_loaded {
                for (c, _ty) in &t.columns {
                    items.push(CompletionItem {
                        kind: CompletionKind::Column,
                        label: c.clone(),
                        detail: format!("{schema}.{table}"),
                        insert: insert_text(c),
                    });
                }
            } else {
                fetch = Some(vec![schema.clone(), table.clone()]);
            }
        }
        for (schema, entries) in &cache.tables {
            for t in entries {
                items.extend(table_items(schema, t));
            }
        }
    } else {
        // Generic mode: cache objects matching the token, plus keywords.
        let keep = |label: &str| score(&token_lc, &label.to_ascii_lowercase()).is_some();
        items.extend(schema_items(cache).into_iter().filter(|i| keep(&i.label)));
        for (schema, entries) in &cache.tables {
            for t in entries {
                items.extend(
                    table_items(schema, t)
                        .into_iter()
                        .filter(|i| keep(&i.label)),
                );
                if t.columns_loaded {
                    for (c, _ty) in &t.columns {
                        if !keep(c) {
                            continue;
                        }
                        items.push(CompletionItem {
                            kind: CompletionKind::Column,
                            label: c.clone(),
                            detail: format!("{schema}.{}", t.name),
                            insert: insert_text(c),
                        });
                    }
                }
            }
        }
    }

    items.extend(keywords_matching(&token_lc));
    result.items = rank(&mut items, &token_lc, false);
    result.fetch = fetch;
    result
}

fn schema_items(cache: &SchemaCache) -> Vec<CompletionItem> {
    cache
        .schemas
        .iter()
        .map(|s| CompletionItem {
            kind: CompletionKind::Schema,
            label: s.clone(),
            detail: "schema".into(),
            insert: insert_text(s),
        })
        .collect()
}

fn table_items(schema: &str, t: &SchemaTable) -> Vec<CompletionItem> {
    let kind = if t.is_view {
        CompletionKind::View
    } else {
        CompletionKind::Table
    };
    vec![CompletionItem {
        kind,
        label: t.name.clone(),
        detail: format!("{schema} · {}", kind.label().to_lowercase()),
        insert: insert_text(&t.name),
    }]
}

fn keywords_matching(token_lc: &str) -> Vec<CompletionItem> {
    SQL_KEYWORDS
        .iter()
        .filter(|k| score(token_lc, &k.to_ascii_lowercase()).is_some())
        .map(|k| CompletionItem {
            kind: CompletionKind::Keyword,
            label: (*k).to_string(),
            detail: String::new(),
            insert: (*k).to_string(),
        })
        .collect()
}

/// 0 = prefix, 1 = substring, 2 = subsequence; None = no match.
fn score(token_lc: &str, candidate_lc: &str) -> Option<u8> {
    if token_lc.is_empty() {
        return Some(9);
    }
    if candidate_lc.starts_with(token_lc) {
        Some(0)
    } else if candidate_lc.contains(token_lc) {
        Some(1)
    } else if is_subsequence(token_lc, candidate_lc) {
        Some(2)
    } else {
        None
    }
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut it = haystack.chars();
    needle.chars().all(|c| it.by_ref().any(|h| h == c))
}

/// Sort in place: match quality → kind priority → alphabetical, capped.
fn rank(items: &mut Vec<CompletionItem>, token_lc: &str, names_first: bool) -> Vec<CompletionItem> {
    // `names_first` (qualified contexts) boosts schema objects over keywords.
    let boost = |it: &CompletionItem| -> u8 {
        if names_first && it.kind == CompletionKind::Keyword {
            50
        } else {
            it.kind.priority()
        }
    };
    items.sort_by(|a, b| {
        let sa = score(token_lc, &a.label.to_ascii_lowercase()).unwrap_or(9);
        let sb = score(token_lc, &b.label.to_ascii_lowercase()).unwrap_or(9);
        (sa, boost(a), a.label.to_lowercase()).cmp(&(sb, boost(b), b.label.to_lowercase()))
    });
    items.truncate(MAX_COMPLETIONS);
    std::mem::take(items)
}

/// Insert text: bare identifier when safe, otherwise double-quoted.
pub fn insert_text(name: &str) -> String {
    let starts_ok = name
        .chars()
        .next()
        .map(|c| c.is_alphabetic() || c == '_')
        .unwrap_or(false);
    let all_ok = name
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    if starts_ok && all_ok {
        name.to_string()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

/// True when the cursor sits inside a string literal or after a `--`
/// comment marker — completions are suppressed there.
fn inside_string_or_comment(prefix: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = prefix.chars().peekable();
    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    in_single = false;
                }
            }
        } else if in_double {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                } else {
                    in_double = false;
                }
            }
        } else if c == '\'' {
            in_single = true;
        } else if c == '"' {
            in_double = true;
        }
    }
    if in_single || in_double {
        return true;
    }
    // `--` comment on the current (last) line.
    let current_line = prefix.rsplit('\n').next().unwrap_or("");
    current_line.contains("--")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, kind: NodeKind, detail: Option<&str>) -> Node {
        Node {
            name: name.to_string(),
            kind,
            detail: detail.map(str::to_string),
            has_children: false,
        }
    }

    fn cache_with_users() -> SchemaCache {
        let mut cache = SchemaCache::default();
        cache.populate_from_nodes(&[], &[node("public", NodeKind::Schema, None)]);
        cache.populate_from_nodes(
            &["public".into()],
            &[
                node("users", NodeKind::Table, None),
                node("v_active_users", NodeKind::View, None),
            ],
        );
        cache.populate_from_nodes(
            &["public".into(), "users".into()],
            &[
                node("id", NodeKind::Column, Some("PK int8")),
                node("email", NodeKind::Column, Some("text")),
                node("created_at", NodeKind::Column, Some("timestamptz")),
            ],
        );
        cache
    }

    #[test]
    fn populate_extracts_schemas_tables_and_columns() {
        let cache = cache_with_users();
        assert_eq!(cache.schemas, vec!["public".to_string()]);
        let t = cache.find_table("users").unwrap();
        assert_eq!(t.0, "public");
        assert!(t.1.columns_loaded);
        assert_eq!(t.1.columns[0], ("id".into(), "int8".into())); // "PK " stripped
        assert!(cache.find_table("v_active_users").unwrap().1.is_view);
    }

    #[test]
    fn generic_mode_ranks_prefix_matches_first() {
        let cache = cache_with_users();
        let r = complete("sel", &cache);
        assert_eq!(r.items.first().unwrap().label, "SELECT");
        assert!(r.items.iter().all(|i| i.kind == CompletionKind::Keyword));
    }

    #[test]
    fn trailing_dot_lists_schema_tables() {
        let cache = cache_with_users();
        let r = complete("SELECT * FROM public.", &cache);
        let labels: Vec<&str> = r.items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"users"));
        assert!(r.fetch.is_none());
    }

    #[test]
    fn from_suggests_tables_and_views() {
        let cache = cache_with_users();
        let r = complete("SELECT * FROM ", &cache);
        let labels: Vec<&str> = r.items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"users"));
        assert!(labels.contains(&"v_active_users"));
        assert!(r.items.iter().any(|i| i.kind == CompletionKind::View));
    }

    #[test]
    fn qualified_table_suggests_columns() {
        let cache = cache_with_users();
        let r = complete("SELECT * FROM users.em", &cache);
        assert_eq!(r.items.first().unwrap().label, "email");
        assert_eq!(r.items.first().unwrap().detail, "text");
        assert!(r.fetch.is_none());
    }

    #[test]
    fn schema_qualifier_suggests_tables() {
        let cache = cache_with_users();
        let r = complete("SELECT * FROM public.use", &cache);
        assert_eq!(r.items.first().unwrap().label, "users");
        assert_eq!(r.items.first().unwrap().detail, "public · table");
    }

    #[test]
    fn unloaded_columns_trigger_background_fetch_hint() {
        let mut cache = cache_with_users();
        // Simulate a table registered without its columns.
        cache.populate_from_nodes(&["public".into()], &[node("orders", NodeKind::Table, None)]);
        let r = complete("SELECT * FROM orders.", &cache);
        assert_eq!(
            r.fetch,
            Some(vec!["public".to_string(), "orders".to_string()])
        );
        assert!(r.items.is_empty() || r.items.iter().all(|i| i.kind == CompletionKind::Keyword));
    }

    #[test]
    fn known_table_elsewhere_gives_column_context() {
        let cache = cache_with_users();
        let r = complete("SELECT * FROM users u WHERE u.id = 1 AND em", &cache);
        assert_eq!(r.items.first().unwrap().label, "email");
    }

    #[test]
    fn no_completion_inside_strings_and_comments() {
        let cache = cache_with_users();
        assert!(complete("SELECT 'abc", &cache).items.is_empty());
        assert!(complete("SELECT \"abc", &cache).items.is_empty());
        assert!(complete("SELECT 1 -- sel", &cache).items.is_empty());
        assert!(!complete("SELECT 'abc' FROM ", &cache).items.is_empty());
    }

    #[test]
    fn quoted_and_special_identifiers_get_quoted_on_insert() {
        assert_eq!(insert_text("users"), "users");
        assert_eq!(insert_text("_tmp"), "_tmp");
        assert_eq!(insert_text("order-status"), "\"order-status\"");
        assert_eq!(insert_text("Weird\"Name"), "\"Weird\"\"Name\"");
    }

    #[test]
    fn current_word_handles_dots_and_underscores() {
        assert_eq!(current_word("SELECT * FROM public.us"), "public.us");
        assert_eq!(current_word("SELECT * FROM "), "");
        assert_eq!(current_word("a b user_"), "user_");
    }

    #[test]
    fn results_are_capped() {
        let cache = cache_with_users();
        let r = complete("", &cache);
        assert!(r.items.len() <= MAX_COMPLETIONS);
    }

    #[test]
    fn wraparound_selection() {
        let mut s = CompletionState {
            items: vec![
                CompletionItem {
                    kind: CompletionKind::Keyword,
                    label: "A".into(),
                    detail: "".into(),
                    insert: "A".into(),
                },
                CompletionItem {
                    kind: CompletionKind::Keyword,
                    label: "B".into(),
                    detail: "".into(),
                    insert: "B".into(),
                },
            ],
            ..Default::default()
        };
        s.move_selection(-1);
        assert_eq!(s.selected, 1);
        s.move_selection(1);
        assert_eq!(s.selected, 0);
    }

    #[test]
    fn dismissed_word_blocks_reopen_until_change() {
        let mut s = CompletionState::default();
        s.mark_dismissed("use");
        s.note_word_change("use");
        assert!(s.dismissed_word.is_some());
        s.note_word_change("users");
        assert!(s.dismissed_word.is_none());
    }

    #[test]
    fn set_tables_preserves_loaded_columns() {
        let mut cache = SchemaCache::default();
        cache.set_tables("public", vec![("users".into(), false)]);
        cache.set_columns("public", "users", vec![("id".into(), "int8".into())]);
        // Explorer reloads the table list: columns must survive.
        cache.set_tables(
            "public",
            vec![("users".into(), false), ("orders".into(), false)],
        );
        let t = cache.table("public", "users").unwrap();
        assert!(t.columns_loaded);
        assert_eq!(t.columns[0].0, "id");
        assert!(!cache.table("public", "orders").unwrap().columns_loaded);
    }
}
