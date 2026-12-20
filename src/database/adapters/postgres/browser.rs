use std::fmt::Write as _;
use std::sync::Arc;

use async_trait::async_trait;
use tokio_postgres::Client;

use super::map_err;
use super::projection::{build_preview_sql, build_sample_query, build_select_list};
use super::value::decode_value;
use crate::database::{
    browser::{Browser, PreviewOptions},
    error::{DbError, DbResult},
    node::Node,
    result_view::ResultView,
    value::{Column, ForeignKeyRef, QueryResult},
};

pub struct PostgresBrowser {
    pub client: Arc<Client>,
}

#[async_trait]
impl Browser for PostgresBrowser {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        match path.len() {
            0 => self.list_schemas().await,
            1 => self.list_relations(&path[0]).await,
            2 => self.list_columns(&path[0], &path[1]).await,
            _ => Ok(vec![]),
        }
    }

    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult> {
        let (schema, table) = parse_relation_path(path)?;

        // Fetch column names + pg_type.typname so unsupported types get cast to ::text.
        let col_meta = self.fetch_column_types(schema, table).await?;
        let primary_keys = self
            .fetch_primary_keys(schema, table)
            .await
            .unwrap_or_default();
        let foreign_keys = self
            .fetch_foreign_keys(schema, table)
            .await
            .unwrap_or_default();
        let select_list = build_select_list(&col_meta);
        let sql = build_preview_sql(schema, table, &select_list, opts);

        let stmt = self.client.prepare(&sql).await.map_err(map_err)?;
        let columns: Vec<Column> = stmt
            .columns()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let data_type = col_meta
                    .get(i)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_else(|| c.type_().name().to_string());
                Column {
                    name: c.name().to_string(),
                    data_type,
                }
            })
            .collect();

        let mut rows = self.client.query(&stmt, &[]).await.map_err(map_err)?;
        let has_more = rows.len() > opts.limit;
        rows.truncate(opts.limit);

        let values = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                (0..row.len())
                    .map(|j| decode_value(row, i, j))
                    .collect::<DbResult<Vec<_>>>()
            })
            .collect::<DbResult<Vec<_>>>()?;

        Ok(QueryResult {
            columns,
            rows: values,
            affected_rows: 0,
            has_more,
            primary_keys,
            foreign_keys,
        })
    }

    async fn describe(&mut self, path: &[String]) -> DbResult<ResultView> {
        let (schema, table) = parse_relation_path(path)?;
        let mut doc = String::new();

        // Relation summary
        let meta = self
            .client
            .query_opt(
                "SELECT c.relkind,
                        GREATEST(c.reltuples::bigint, 0) AS est_rows,
                        pg_size_pretty(pg_total_relation_size(c.oid)) AS total_size,
                        pg_size_pretty(pg_table_size(c.oid)) AS table_size,
                        pg_size_pretty(pg_indexes_size(c.oid)) AS index_size
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = $1 AND c.relname = $2",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        let _ = writeln!(doc, "RELATION: {schema}.{table}");
        if let Some(r) = meta {
            let kind = match r.get::<_, i8>(0) as u8 as char {
                'r' => "TABLE",
                'v' => "VIEW",
                'm' => "MATERIALIZED VIEW",
                'f' => "FOREIGN TABLE",
                'p' => "PARTITIONED TABLE",
                _ => "RELATION",
            };
            let est_rows: i64 = r.get(1);
            let total_size: String = r.get(2);
            let table_size: String = r.get(3);
            let index_size: String = r.get(4);
            let _ = writeln!(doc, "TYPE:     {kind}");
            let _ = writeln!(doc, "EST ROWS: ~{est_rows}");
            let _ = writeln!(
                doc,
                "SIZE:     {total_size} (table: {table_size}, indexes: {index_size})"
            );
        }

        // Columns
        let cols = self
            .client
            .query(
                "SELECT a.attname,
                        format_type(a.atttypid, a.atttypmod) AS data_type,
                        a.attnotnull,
                        pg_get_expr(ad.adbin, ad.adrelid) AS default_expr,
                        EXISTS (
                            SELECT 1 FROM pg_constraint con
                            WHERE con.conrelid = a.attrelid
                              AND con.contype = 'p'
                              AND a.attnum = ANY(con.conkey)
                        ) AS is_pk
                 FROM pg_attribute a
                 JOIN pg_class c ON c.oid = a.attrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 LEFT JOIN pg_attrdef ad ON ad.adrelid = a.attrelid AND ad.adnum = a.attnum
                 WHERE n.nspname = $1 AND c.relname = $2
                   AND a.attnum > 0 AND NOT a.attisdropped
                 ORDER BY a.attnum",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        let _ = writeln!(doc, "\nCOLUMNS ({})", cols.len());
        let _ = writeln!(doc, "{}", "─".repeat(64));
        for row in cols {
            let name: String = row.get(0);
            let ty: String = row.get(1);
            let not_null: bool = row.get(2);
            let default: Option<String> = row.get(3);
            let is_pk: bool = row.get(4);
            let mut flags = Vec::new();
            if is_pk {
                flags.push("PK");
            }
            if not_null {
                flags.push("NOT NULL");
            }
            let flag_str = if flags.is_empty() {
                String::new()
            } else {
                format!("  [{}]", flags.join(", "))
            };
            let def_str = default
                .map(|d| format!("  DEFAULT {d}"))
                .unwrap_or_default();
            let _ = writeln!(doc, "  {name:<24} {ty}{flag_str}{def_str}");
        }

        // Indexes
        let indexes = self
            .client
            .query(
                "SELECT indexname, indexdef
                 FROM pg_indexes
                 WHERE schemaname = $1 AND tablename = $2
                 ORDER BY indexname",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        let _ = writeln!(doc, "\nINDEXES ({})", indexes.len());
        let _ = writeln!(doc, "{}", "─".repeat(64));
        if indexes.is_empty() {
            let _ = writeln!(doc, "  (none)");
        } else {
            for row in indexes {
                let name: String = row.get(0);
                let def: String = row.get(1);
                let _ = writeln!(doc, "  {name}\n    {def}");
            }
        }

        // Foreign keys
        let fks = self
            .client
            .query(
                "SELECT conname, pg_get_constraintdef(con.oid)
                 FROM pg_constraint con
                 JOIN pg_class c ON c.oid = con.conrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = $1 AND c.relname = $2 AND con.contype = 'f'
                 ORDER BY conname",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        let _ = writeln!(doc, "\nFOREIGN KEYS ({})", fks.len());
        let _ = writeln!(doc, "{}", "─".repeat(64));
        if fks.is_empty() {
            let _ = writeln!(doc, "  (none)");
        } else {
            for row in fks {
                let name: String = row.get(0);
                let def: String = row.get(1);
                let _ = writeln!(doc, "  {name}: {def}");
            }
        }

        Ok(ResultView::Document(doc))
    }

    fn sample_query(&self, path: &[String], limit: usize) -> DbResult<String> {
        let (schema, table) = parse_relation_path(path)?;
        Ok(build_sample_query(schema, table, limit))
    }
}

impl PostgresBrowser {
    async fn list_schemas(&mut self) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT schema_name FROM information_schema.schemata
                 WHERE schema_name NOT IN ('pg_catalog', 'information_schema')
                   AND schema_name NOT LIKE 'pg_toast%'
                   AND schema_name NOT LIKE 'pg_temp%'
                 ORDER BY schema_name",
                &[],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| Node::schema(r.get::<_, String>(0)))
            .collect())
    }

    async fn list_relations(&mut self, schema: &str) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT c.relname, c.relkind
                 FROM pg_class c
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = $1 AND c.relkind IN ('r','p','v','m','f')
                 ORDER BY
                   CASE c.relkind WHEN 'r' THEN 0 WHEN 'p' THEN 1 WHEN 'v' THEN 2 WHEN 'm' THEN 3 ELSE 4 END,
                   c.relname",
                &[&schema],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| {
                let name: String = r.get(0);
                match r.get::<_, i8>(1) as u8 as char {
                    'v' => Node::view(name, None),
                    'm' => Node::view(name, Some("matview".into())),
                    'f' => Node::table(name, Some("foreign".into())),
                    'p' => Node::table(name, Some("part".into())),
                    _ => Node::table(name, None),
                }
            })
            .collect())
    }

    async fn list_columns(&mut self, schema: &str, table: &str) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT a.attname,
                        format_type(a.atttypid, a.atttypmod) AS data_type,
                        EXISTS (
                            SELECT 1 FROM pg_constraint con
                            WHERE con.conrelid = a.attrelid
                              AND con.contype = 'p'
                              AND a.attnum = ANY(con.conkey)
                        ) AS is_pk
                 FROM pg_attribute a
                 JOIN pg_class c ON c.oid = a.attrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname = $1 AND c.relname = $2
                   AND a.attnum > 0 AND NOT a.attisdropped
                 ORDER BY a.attnum",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| {
                let name: String = r.get(0);
                let ty: String = r.get(1);
                let is_pk: bool = r.get(2);
                let detail = if is_pk { format!("PK {ty}") } else { ty };
                Node::column(name, detail)
            })
            .collect())
    }

    async fn fetch_column_types(
        &mut self,
        schema: &str,
        table: &str,
    ) -> DbResult<Vec<(String, String)>> {
        let rows = self
            .client
            .query(
                "SELECT a.attname, t.typname
                 FROM pg_attribute a
                 JOIN pg_class c ON c.oid = a.attrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 JOIN pg_type t ON t.oid = a.atttypid
                 WHERE n.nspname = $1 AND c.relname = $2
                   AND a.attnum > 0 AND NOT a.attisdropped
                 ORDER BY a.attnum",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| (r.get::<_, String>(0), r.get::<_, String>(1)))
            .collect())
    }

    async fn fetch_primary_keys(&mut self, schema: &str, table: &str) -> DbResult<Vec<String>> {
        let rows = self
            .client
            .query(
                "SELECT a.attname
                 FROM pg_constraint con
                 JOIN pg_class c ON c.oid = con.conrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 JOIN LATERAL unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord) ON true
                 JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = k.attnum
                 WHERE n.nspname = $1 AND c.relname = $2 AND con.contype = 'p'
                 ORDER BY k.ord",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        Ok(rows.iter().map(|r| r.get::<_, String>(0)).collect())
    }

    async fn fetch_foreign_keys(
        &mut self,
        schema: &str,
        table: &str,
    ) -> DbResult<Vec<ForeignKeyRef>> {
        let rows = self
            .client
            .query(
                "SELECT a.attname AS col,
                        rn.nspname AS ref_schema,
                        rc.relname AS ref_table,
                        ra.attname AS ref_col
                 FROM pg_constraint con
                 JOIN pg_class c ON c.oid = con.conrelid
                 JOIN pg_namespace n ON n.oid = c.relnamespace
                 JOIN pg_class rc ON rc.oid = con.confrelid
                 JOIN pg_namespace rn ON rn.oid = rc.relnamespace
                 JOIN LATERAL unnest(con.conkey, con.confkey) AS k(attnum, ref_attnum) ON true
                 JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = k.attnum
                 JOIN pg_attribute ra ON ra.attrelid = rc.oid AND ra.attnum = k.ref_attnum
                 WHERE n.nspname = $1 AND c.relname = $2 AND con.contype = 'f'
                 ORDER BY a.attname",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| ForeignKeyRef {
                column: r.get(0),
                ref_schema: r.get(1),
                ref_table: r.get(2),
                ref_column: r.get(3),
            })
            .collect())
    }
}

fn parse_relation_path(path: &[String]) -> DbResult<(&str, &str)> {
    match path {
        [s, t] => Ok((s.as_str(), t.as_str())),
        _ => Err(DbError::Internal(
            "relation path must be [schema, table]".into(),
        )),
    }
}
