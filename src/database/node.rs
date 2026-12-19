#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub kind: NodeKind,
    pub detail: Option<String>,
    pub has_children: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum NodeKind {
    Group,
    Schema,
    Table,
    View,
    Column,
    Key,
    Field,
}

impl NodeKind {
    pub fn is_previewable(self) -> bool {
        matches!(self, Self::Table | Self::View | Self::Key)
    }
}

impl Node {
    pub fn schema(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Schema,
            detail: None,
            has_children: true,
        }
    }

    pub fn table(name: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Table,
            detail,
            has_children: true,
        }
    }

    pub fn view(name: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::View,
            detail,
            has_children: true,
        }
    }

    pub fn column(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Column,
            detail: Some(ty.into()),
            has_children: false,
        }
    }

    pub fn group(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Group,
            detail: None,
            has_children: true,
        }
    }

    #[allow(dead_code)]
    pub fn key(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Key,
            detail: Some(ty.into()),
            has_children: true,
        }
    }

    #[allow(dead_code)]
    pub fn leaf(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Field,
            detail: None,
            has_children: false,
        }
    }
}
