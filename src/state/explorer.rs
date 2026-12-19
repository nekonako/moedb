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

    fn has_loading(&self) -> bool {
        self.load_state == LoadState::Loading || self.children.iter().any(Self::has_loading)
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

    pub fn has_loading(&self) -> bool {
        self.root.has_loading()
    }

    pub fn visible_paths(&self) -> Vec<Vec<usize>> {
        let mut out = vec![];
        let needle = self.search.trim().to_ascii_lowercase();
        if needle.is_empty() {
            collect(&self.root, &mut vec![], &mut out);
        } else {
            collect_filtered(&self.root, &mut vec![], &needle, &mut out);
        }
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

    pub fn jump_top(&mut self) {
        if let Some(first) = self.visible_paths().into_iter().next() {
            self.selected = first;
        }
    }

    pub fn jump_bottom(&mut self) {
        if let Some(last) = self.visible_paths().into_iter().last() {
            self.selected = last;
        }
    }

    pub fn select_parent(&mut self) {
        if !self.selected.is_empty() {
            self.selected.pop();
        }
    }

    pub fn clamp_selection(&mut self) {
        let visible = self.visible_paths();
        if visible.is_empty() {
            self.selected.clear();
            return;
        }
        if !visible.contains(&self.selected) {
            self.selected = visible[0].clone();
        }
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

/// Include a node if its name matches `needle` OR any descendant matches.
/// Always includes root so the tree stays anchored.
fn collect_filtered(
    node: &TreeNode,
    path: &mut Vec<usize>,
    needle: &str,
    out: &mut Vec<Vec<usize>>,
) -> bool {
    let self_matches = path.is_empty() || node.node.name.to_ascii_lowercase().contains(needle);
    let slot = out.len();
    out.push(path.clone());

    let mut any_child_matches = false;
    for (i, child) in node.children.iter().enumerate() {
        path.push(i);
        if collect_filtered(child, path, needle, out) {
            any_child_matches = true;
        }
        path.pop();
    }

    if self_matches || any_child_matches {
        true
    } else {
        out.truncate(slot);
        false
    }
}
