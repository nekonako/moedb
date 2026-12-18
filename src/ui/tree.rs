use crate::database::metadata::{Column, Relation, RelationKind, Schema};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadState {
    Unloaded,
    Loaded,
    Loading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Database,
    Schema,
    Tables,
    Table,
    Views,
    View,
    Extensions,
    Empty,
    Columns,
    Column,
}

impl NodeKind {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Database => "◈",
            Self::Schema => "▤",
            Self::Tables => "▦",
            Self::Table => "▧",
            Self::Views => "▧",
            Self::View => "◇",
            Self::Extensions => "⊞",
            Self::Columns => "▤",
            Self::Column => "·",
            Self::Empty => "·",
        }
    }

    pub fn is_expandable(self) -> bool {
        matches!(
            self,
            Self::Database
                | Self::Schema
                | Self::Tables
                | Self::Table
                | Self::Views
                | Self::Extensions
                | Self::Columns
        )
    }
}

impl fmt::Display for NodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.icon())
    }
}

#[derive(Debug, Clone)]
pub struct TreeNode {
    pub name: String,
    pub kind: NodeKind,
    pub expanded: bool,
    pub children: Vec<TreeNode>,
    pub load_state: LoadState,
}

impl TreeNode {
    pub fn new(
        name: impl Into<String>,
        kind: NodeKind,
        expanded: bool,
        children: Vec<TreeNode>,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            expanded,
            children,
            load_state: LoadState::Loaded,
        }
    }

    pub fn unloaded(name: impl Into<String>, kind: NodeKind) -> Self {
        Self {
            name: name.into(),
            kind,
            expanded: false,
            children: vec![],
            load_state: LoadState::Unloaded,
        }
    }

    pub fn leaf(name: impl Into<String>, kind: NodeKind) -> Self {
        Self::new(name, kind, false, vec![])
    }

    pub fn is_expandable(&self) -> bool {
        self.kind.is_expandable() && self.load_state != LoadState::Loading
    }
}

#[derive(Debug, Clone)]
pub struct ExplorerState {
    pub root: TreeNode,
    pub selected: Vec<usize>,

    // Search state
    pub searching: bool,
    pub query: String,
}

impl ExplorerState {
    pub fn new(root: TreeNode) -> Self {
        Self {
            root,
            selected: vec![],
            searching: false,
            query: String::new(),
        }
    }

    pub fn mock() -> Self {
        use NodeKind::*;

        let root = TreeNode::new(
            "postgres",
            Database,
            true,
            vec![
                TreeNode::new(
                    "Schemas",
                    Schema,
                    true,
                    vec![
                        TreeNode::new(
                            "public",
                            Schema,
                            true,
                            vec![
                                TreeNode::new(
                                    "Tables",
                                    Tables,
                                    true,
                                    vec![
                                        TreeNode::leaf("users", Table),
                                        TreeNode::leaf("posts", Table),
                                        TreeNode::leaf("comments", Table),
                                    ],
                                ),
                                TreeNode::new(
                                    "Views",
                                    Views,
                                    false,
                                    vec![
                                        TreeNode::leaf("active_users", View),
                                        TreeNode::leaf("published_posts", View),
                                    ],
                                ),
                            ],
                        ),
                        TreeNode::new(
                            "auth",
                            Schema,
                            false,
                            vec![TreeNode::new(
                                "Tables",
                                Tables,
                                false,
                                vec![
                                    TreeNode::leaf("identities", Table),
                                    TreeNode::leaf("sessions", Table),
                                ],
                            )],
                        ),
                    ],
                ),
                TreeNode::new(
                    "Extensions",
                    Extensions,
                    false,
                    vec![
                        TreeNode::leaf("uuid-ossp", Extensions),
                        TreeNode::leaf("pgcrypto", Extensions),
                    ],
                ),
            ],
        );

        Self::new(root)
    }

    fn node_at<'a>(root: &'a TreeNode, path: &[usize]) -> Option<&'a TreeNode> {
        let mut node = root;

        for &index in path {
            node = node.children.get(index)?;
        }

        Some(node)
    }

    fn node_at_mut<'a>(root: &'a mut TreeNode, path: &[usize]) -> Option<&'a mut TreeNode> {
        let mut node = root;

        for &index in path {
            node = node.children.get_mut(index)?;
        }

        Some(node)
    }

    pub fn selected_node(&self) -> Option<&TreeNode> {
        Self::node_at(&self.root, &self.selected)
    }

    /// Returns visible paths in depth-first order.
    pub fn visible_nodes(&self) -> Vec<Vec<usize>> {
        let mut paths = Vec::new();

        Self::collect_visible(&self.root, &mut vec![], &mut paths);

        if self.query.is_empty() {
            return paths;
        }

        paths
            .into_iter()
            .filter(|path| {
                Self::node_at(&self.root, path)
                    .map(|node| {
                        node.name
                            .to_lowercase()
                            .contains(&self.query.to_lowercase())
                    })
                    .unwrap_or(false)
            })
            .collect()
    }

    fn collect_visible(node: &TreeNode, path: &mut Vec<usize>, output: &mut Vec<Vec<usize>>) {
        output.push(path.clone());

        if !node.expanded {
            return;
        }

        for (index, child) in node.children.iter().enumerate() {
            path.push(index);

            Self::collect_visible(child, path, output);

            path.pop();
        }
    }

    pub fn move_selection(&mut self, offset: isize) {
        let nodes = self.visible_nodes();

        if nodes.is_empty() {
            return;
        }

        let current = nodes
            .iter()
            .position(|path| *path == self.selected)
            .unwrap_or(0);

        let next = (current as isize + offset).clamp(0, nodes.len() as isize - 1) as usize;

        self.selected = nodes[next].clone();
    }

    pub fn toggle_selected(&mut self) {
        if let Some(node) = Self::node_at_mut(&mut self.root, &self.selected) {
            if node.is_expandable() {
                node.expanded = !node.expanded;
            }
        }

        self.normalize_selection();
    }

    pub fn select_parent(&mut self) {
        if !self.selected.is_empty() {
            self.selected.pop();
        }
    }

    pub fn open_selected(&self) -> Option<String> {
        let node = self.selected_node()?;

        if node.kind == NodeKind::Table {
            return Some(node.name.clone());
        }

        None
    }

    pub fn begin_search(&mut self) {
        self.searching = true;
        self.query.clear();
    }

    pub fn end_search(&mut self) {
        self.searching = false;
        self.query.clear();
        self.normalize_selection();
    }

    pub fn push_search(&mut self, character: char) {
        self.query.push(character);
        self.normalize_selection();
    }

    pub fn pop_search(&mut self) {
        self.query.pop();
        self.normalize_selection();
    }

    pub fn normalize_selection(&mut self) {
        let nodes = self.visible_nodes();

        if nodes.is_empty() {
            return;
        }

        if !nodes.iter().any(|path| *path == self.selected) {
            self.selected = nodes[0].clone();
        }
    }

    pub fn node_at_for_render<'a>(root: &'a TreeNode, path: &[usize]) -> Option<&'a TreeNode> {
        Self::node_at(root, path)
    }

    // pub fn from_metadata(
    //     database_name: impl Into<String>,
    //     schemas: Vec<Schema>,
    //     relations: Vec<Relation>,
    // ) -> Self {
    //     use NodeKind::*;
    //
    //     let schema_nodes = schemas
    //         .into_iter()
    //         .map(|schema| {
    //             let schema_relations: Vec<_> = relations
    //                 .iter()
    //                 .filter(|relation| relation.schema == schema.name)
    //                 .collect();
    //
    //             let tables = schema_relations
    //                 .iter()
    //                 .filter(|relation| {
    //                     matches!(
    //                         relation.kind,
    //                         RelationKind::Table
    //                             | RelationKind::PartitionedTable
    //                             | RelationKind::ForeignTable
    //                     )
    //                 })
    //                 .map(|relation| TreeNode::leaf(&relation.name, Table))
    //                 .collect();
    //
    //             let views = schema_relations
    //                 .iter()
    //                 .filter(|relation| {
    //                     matches!(
    //                         relation.kind,
    //                         RelationKind::View | RelationKind::MaterializedView
    //                     )
    //                 })
    //                 .map(|relation| TreeNode::leaf(&relation.name, View))
    //                 .collect();
    //
    //             TreeNode::new(
    //                 schema.name,
    //                 Schema,
    //                 true,
    //                 vec![
    //                     TreeNode::new("Tables", Tables, true, tables),
    //                     TreeNode::new("Views", Views, true, views),
    //                 ],
    //             )
    //         })
    //         .collect();
    //
    //     let root = TreeNode::new(
    //         database_name,
    //         Database,
    //         true,
    //         vec![TreeNode::new("Schemas", Schema, true, schema_nodes)],
    //     );
    //
    //     Self::new(root)
    // }
    //
    pub fn from_metadata(database_name: impl Into<String>, schemas: Vec<Schema>) -> Self {
        use NodeKind::*;

        let schema_nodes = schemas
            .into_iter()
            .map(|schema| TreeNode::unloaded(schema.name, Schema))
            .collect();

        let root = TreeNode::new(
            database_name,
            Database,
            true,
            vec![TreeNode::new("Schemas", Schema, true, schema_nodes)],
        );

        Self::new(root)
    }

    pub fn set_selected_load_state(&mut self, state: LoadState) {
        if let Some(node) = Self::node_at_mut(&mut self.root, &self.selected) {
            node.load_state = state;
        }
    }

    pub fn set_selected_schema_relations(&mut self, relations: Vec<Relation>) {
        let Some(node) = Self::node_at_mut(&mut self.root, &self.selected) else {
            return;
        };

        if node.kind != NodeKind::Schema {
            return;
        }

        let schema_name = node.name.clone();

        let tables: Vec<_> = relations
            .iter()
            .filter(|relation| {
                relation.schema == schema_name
                    && matches!(
                        relation.kind,
                        RelationKind::Table
                            | RelationKind::PartitionedTable
                            | RelationKind::ForeignTable
                    )
            })
            .map(|relation| TreeNode::unloaded(&relation.name, NodeKind::Table))
            .collect();

        let views: Vec<_> = relations
            .iter()
            .filter(|relation| {
                relation.schema == schema_name
                    && matches!(
                        relation.kind,
                        RelationKind::View | RelationKind::MaterializedView
                    )
            })
            .map(|relation| TreeNode::leaf(&relation.name, NodeKind::View))
            .collect();

        let mut children = Vec::new();

        if !tables.is_empty() {
            children.push(TreeNode::new("Tables", NodeKind::Tables, false, tables));
        }

        if !views.is_empty() {
            children.push(TreeNode::new("Views", NodeKind::Views, false, views));
        }

        if children.is_empty() {
            children.push(TreeNode::leaf("No relations", NodeKind::Empty));
        }

        node.children = children;
        node.load_state = LoadState::Loaded;
        node.expanded = true;
    }

    pub fn set_selected_table_columns(&mut self) {
        let Some(node) = Self::node_at_mut(&mut self.root, &self.selected) else {
            return;
        };

        if node.kind != NodeKind::Table {
            return;
        }

        node.children = vec![TreeNode::unloaded("Columns", NodeKind::Columns)];

        node.load_state = LoadState::Loaded;
        node.expanded = true;
    }

    pub fn selected_table_context(&self) -> Option<(String, String)> {
        let mut current = &self.root;
        let mut schema = None;
        let mut table = None;

        for &index in &self.selected {
            current = current.children.get(index)?;

            match current.kind {
                NodeKind::Schema
                    if current
                        .children
                        .iter()
                        .any(|child| matches!(child.kind, NodeKind::Tables | NodeKind::Views)) =>
                {
                    schema = Some(current.name.clone());
                }
                NodeKind::Table => {
                    table = Some(current.name.clone());
                }
                _ => {}
            }
        }

        Some((schema?, table?))
    }

    pub fn set_selected_columns(&mut self, columns: Vec<Column>) {
        let Some(node) = Self::node_at_mut(&mut self.root, &self.selected) else {
            return;
        };

        if node.kind != NodeKind::Columns {
            return;
        }

        node.children = columns
            .into_iter()
            .map(|column| {
                let name = if column.primary_key {
                    format!("🔑 {} ({})", column.name, column.data_type)
                } else {
                    format!("{} ({})", column.name, column.data_type)
                };

                TreeNode::leaf(name, NodeKind::Column)
            })
            .collect();

        if node.children.is_empty() {
            node.children
                .push(TreeNode::leaf("No columns", NodeKind::Empty));
        }

        node.load_state = LoadState::Loaded;
        node.expanded = true;
    }
}
