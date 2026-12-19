use crate::database::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadState {
    Unloaded,
    Loading,
    Loaded,
}

#[derive(Debug, Clone)]
pub struct TreeNode {
    pub node: Node,
    pub expanded: bool,
    pub load_state: LoadState,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn root(name: impl Into<String>) -> Self {
        Self {
            node: Node::group(name),
            expanded: true,
            load_state: LoadState::Unloaded,
            children: vec![],
        }
    }

    pub fn from_node(node: Node) -> Self {
        Self {
            node,
            expanded: false,
            load_state: LoadState::Unloaded,
            children: vec![],
        }
    }
}

pub struct ExplorerState {
    pub root: TreeNode,
    pub selected: Vec<usize>,
    pub searching: bool,
    pub search: String,
}

impl ExplorerState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            root: TreeNode::root(name),
            selected: vec![],
            searching: false,
            search: String::new(),
        }
    }

    pub fn visible_paths(&self) -> Vec<Vec<usize>> {
        let mut out = vec![];
        collect(&self.root, &mut vec![], &mut out);
        out
    }

    pub fn node_at(&self, path: &[usize]) -> Option<&TreeNode> {
        let mut current = &self.root;
        for &i in path {
            current = current.children.get(i)?;
        }
        Some(current)
    }

    pub fn node_at_mut(&mut self, path: &[usize]) -> Option<&mut TreeNode> {
        let mut current = &mut self.root;
        for &i in path {
            current = current.children.get_mut(i)?;
        }
        Some(current)
    }

    pub fn name_path(&self, index_path: &[usize]) -> Vec<String> {
        let mut names = vec![];
        let mut current = &self.root;
        for &i in index_path {
            if let Some(child) = current.children.get(i) {
                names.push(child.node.name.clone());
                current = child;
            }
        }
        names
    }

    pub fn move_selection(&mut self, delta: isize) {
        let visible = self.visible_paths();
        if visible.is_empty() {
            return;
        }
        let pos = visible
            .iter()
            .position(|p| p == &self.selected)
            .unwrap_or(0) as isize;
        let next = (pos + delta).clamp(0, visible.len() as isize - 1) as usize;
        self.selected = visible[next].clone();
    }
}

fn collect(node: &TreeNode, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    out.push(path.clone());
    if node.expanded {
        for (i, child) in node.children.iter().enumerate() {
            path.push(i);
            collect(child, path, out);
            path.pop();
        }
    }
}
