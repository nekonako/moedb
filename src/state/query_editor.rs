use crate::database::QueryLanguage;

const MAX_HISTORY: usize = 100;
const MAX_UNDO: usize = 200;

/// A full editor state snapshot captured before a text mutation.
#[derive(Clone)]
struct Snapshot {
    lines: Vec<String>,
    row: usize,
    col: usize,
}

pub struct QueryEditor {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub language: QueryLanguage,
    pub history: Vec<String>,
    history_index: Option<usize>,
    history_draft: Option<String>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    last_coalesce: Option<&'static str>,
    bulk: bool,
}

impl Default for QueryEditor {
    fn default() -> Self {
        Self {
            lines: vec![String::new()],
            cursor_row: 0,
            cursor_col: 0,
            language: QueryLanguage::Sql,
            history: vec![],
            history_index: None,
            history_draft: None,
            undo_stack: vec![],
            redo_stack: vec![],
            last_coalesce: None,
            bulk: false,
        }
    }
}

impl QueryEditor {
    pub fn with_text(text: &str, language: QueryLanguage) -> Self {
        let lines = if text.is_empty() {
            vec![String::new()]
        } else {
            text.split('\n').map(|s| s.to_string()).collect()
        };
        Self {
            lines,
            cursor_row: 0,
            cursor_col: 0,
            language,
            history: vec![],
            history_index: None,
            history_draft: None,
            undo_stack: vec![],
            redo_stack: vec![],
            last_coalesce: None,
            bulk: false,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn set_text(&mut self, text: &str) {
        self.record_edit(None);
        self.lines = if text.is_empty() {
            vec![String::new()]
        } else {
            text.split('\n').map(|s| s.to_string()).collect()
        };
        self.cursor_row = self.lines.len() - 1;
        self.cursor_col = self.lines[self.cursor_row].chars().count();
    }

    pub fn seed_history(&mut self, entries: &[String]) {
        self.history = entries.to_vec();
        self.history_index = None;
        self.history_draft = None;
    }

    pub fn cursor_byte_offset(&self) -> usize {
        let mut offset = 0;
        for (i, line) in self.lines.iter().enumerate() {
            if i < self.cursor_row {
                offset += line.len() + 1; // +1 for '\n'
            } else {
                offset += char_to_byte(line, self.cursor_col);
                break;
            }
        }
        offset
    }

    pub fn insert_char(&mut self, ch: char) {
        self.history_index = None;
        self.record_edit(Some("char"));
        let line = &mut self.lines[self.cursor_row];
        let byte = char_to_byte(line, self.cursor_col);
        line.insert(byte, ch);
        self.cursor_col += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        self.history_index = None;
        self.record_edit(None);
        self.bulk = true;
        for ch in s.chars() {
            if ch == '\n' {
                self.insert_newline();
            } else if ch != '\r' {
                self.insert_char(ch);
            }
        }
        self.bulk = false;
    }

    pub fn backspace(&mut self) {
        self.history_index = None;
        self.record_edit(Some("backspace"));
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];
            let byte = char_to_byte(line, self.cursor_col - 1);
            line.remove(byte);
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            let current = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
            self.lines[self.cursor_row].push_str(&current);
        }
    }

    pub fn delete(&mut self) {
        self.history_index = None;
        self.record_edit(Some("delete"));
        let line_len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < line_len {
            let line = &mut self.lines[self.cursor_row];
            let byte = char_to_byte(line, self.cursor_col);
            line.remove(byte);
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
        }
    }

    pub fn delete_word_back(&mut self) {
        if self.cursor_col == 0 {
            self.backspace();
            return;
        }
        self.history_index = None;
        self.record_edit(Some("word"));
        let target = prev_word_col(&self.lines[self.cursor_row], self.cursor_col);
        let line = &mut self.lines[self.cursor_row];
        let start = char_to_byte(line, target);
        let end = char_to_byte(line, self.cursor_col);
        line.replace_range(start..end, "");
        self.cursor_col = target;
    }

    pub fn kill_to_line_start(&mut self) {
        if self.cursor_col == 0 {
            return;
        }
        self.history_index = None;
        self.record_edit(Some("kill"));
        let line = &mut self.lines[self.cursor_row];
        let end = char_to_byte(line, self.cursor_col);
        line.replace_range(0..end, "");
        self.cursor_col = 0;
    }

    pub fn insert_newline(&mut self) {
        self.history_index = None;
        self.record_edit(Some("newline"));
        let line = &mut self.lines[self.cursor_row];
        let byte = char_to_byte(line, self.cursor_col);
        let rest = line.split_off(byte);
        self.lines.insert(self.cursor_row + 1, rest);
        self.cursor_row += 1;
        self.cursor_col = 0;
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < len {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor_col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_col = self.lines[self.cursor_row].chars().count();
    }

    pub fn move_word_left(&mut self) {
        if self.cursor_col == 0 {
            if self.cursor_row > 0 {
                self.cursor_row -= 1;
                self.cursor_col = self.lines[self.cursor_row].chars().count();
            }
            return;
        }
        self.cursor_col = prev_word_col(&self.lines[self.cursor_row], self.cursor_col);
    }

    pub fn move_word_right(&mut self) {
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col >= len {
            if self.cursor_row + 1 < self.lines.len() {
                self.cursor_row += 1;
                self.cursor_col = 0;
            }
            return;
        }
        self.cursor_col = next_word_col(&self.lines[self.cursor_row], self.cursor_col);
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.apply_snapshot(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.apply_snapshot(next);
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            lines: self.lines.clone(),
            row: self.cursor_row,
            col: self.cursor_col,
        }
    }

    fn apply_snapshot(&mut self, snap: Snapshot) {
        self.lines = snap.lines;
        self.cursor_row = snap.row.min(self.lines.len() - 1);
        self.cursor_col = snap.col.min(self.lines[self.cursor_row].chars().count());
        self.last_coalesce = None;
        self.history_index = None;
    }

    /// Capture the pre-edit state unless it belongs to a run of identical
    /// consecutive edits (coalescing) or we are inside a bulk insert.
    fn record_edit(&mut self, coalesce: Option<&'static str>) {
        if self.bulk {
            return;
        }
        self.redo_stack.clear();
        if let Some(tag) = coalesce
            && self.last_coalesce == Some(tag)
        {
            return;
        }
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.last_coalesce = coalesce;
    }

    pub fn push_history(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.history.last().map(String::as_str) != Some(trimmed) {
            self.history.push(trimmed.to_string());
            if self.history.len() > MAX_HISTORY {
                self.history.remove(0);
            }
        }
        self.history_index = None;
        self.history_draft = None;
    }

    pub fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next_idx = match self.history_index {
            None => {
                self.history_draft = Some(self.text());
                self.history.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_index = Some(next_idx);
        let entry = self.history[next_idx].clone();
        self.set_text(&entry);
    }

    pub fn history_next(&mut self) {
        let Some(curr) = self.history_index else {
            return;
        };
        if curr + 1 < self.history.len() {
            let next_idx = curr + 1;
            self.history_index = Some(next_idx);
            let entry = self.history[next_idx].clone();
            self.set_text(&entry);
        } else {
            self.history_index = None;
            let draft = self.history_draft.take().unwrap_or_default();
            self.set_text(&draft);
        }
    }
}

fn char_to_byte(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map(|(b, _)| b).unwrap_or(s.len())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_col(line: &str, col: usize) -> usize {
    let chars: Vec<char> = line.chars().collect();
    let mut i = col.min(chars.len());
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    if i > 0 && is_word_char(chars[i - 1]) {
        while i > 0 && is_word_char(chars[i - 1]) {
            i -= 1;
        }
    } else {
        while i > 0 && !is_word_char(chars[i - 1]) && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
    }
    i
}

fn next_word_col(line: &str, col: usize) -> usize {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut i = col.min(len);
    if i < len && is_word_char(chars[i]) {
        while i < len && is_word_char(chars[i]) {
            i += 1;
        }
    } else {
        while i < len && !is_word_char(chars[i]) && !chars[i].is_whitespace() {
            i += 1;
        }
    }
    while i < len && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_unicode_editing_and_word_movement() {
        let mut ed = QueryEditor::default();
        ed.insert_str("SELECT 'héllo world'");
        ed.move_word_left();
        ed.move_word_left();
        assert_eq!(ed.lines[0].chars().nth(ed.cursor_col), Some('w'));
        ed.delete_word_back();
        assert_eq!(ed.text(), "SELECT 'world'");
        ed.kill_to_line_start();
        assert_eq!(ed.text(), "world'");
    }

    #[test]
    fn history_navigation_restores_draft() {
        let mut ed = QueryEditor::default();
        ed.push_history("SELECT 1;");
        ed.push_history("SELECT 2;");
        ed.set_text("SELECT draft");
        ed.history_prev();
        assert_eq!(ed.text(), "SELECT 2;");
        ed.history_prev();
        assert_eq!(ed.text(), "SELECT 1;");
        ed.history_next();
        assert_eq!(ed.text(), "SELECT 2;");
        ed.history_next();
        assert_eq!(ed.text(), "SELECT draft");
    }

    #[test]
    fn undo_redo_coalesces_consecutive_keystrokes() {
        let mut ed = QueryEditor::default();
        ed.insert_str("SELECT");
        // Typing each character individually coalesces into one undo step.
        for ch in " 1".chars() {
            ed.insert_char(ch);
        }
        assert_eq!(ed.text(), "SELECT 1");
        // Undoing removes the whole " 1" run in one step (coalesced),
        // then the paste itself in a second step.
        assert!(ed.undo());
        assert_eq!(ed.text(), "SELECT");
        assert!(ed.undo());
        assert_eq!(ed.text(), "");
        assert!(!ed.undo());
        assert!(ed.redo());
        assert_eq!(ed.text(), "SELECT");
        assert!(ed.redo());
        assert_eq!(ed.text(), "SELECT 1");
    }

    #[test]
    fn undo_redo_restores_cursor_and_groups_distinct_ops() {
        let mut ed = QueryEditor::default();
        ed.insert_str("SELECT 1;");
        ed.insert_newline();
        ed.insert_str("SELECT 2;");
        assert_eq!(ed.text(), "SELECT 1;\nSELECT 2;");
        // Three distinct transactions: paste, newline, paste.
        assert!(ed.undo());
        assert_eq!(ed.text(), "SELECT 1;\n");
        assert!(ed.undo());
        assert_eq!(ed.text(), "SELECT 1;");
        assert!(ed.undo());
        assert_eq!(ed.text(), "");
        assert!(ed.redo());
        assert_eq!(ed.text(), "SELECT 1;");
        assert!(ed.redo());
        assert_eq!(ed.text(), "SELECT 1;\n");
        assert!(ed.redo());
        assert_eq!(ed.text(), "SELECT 1;\nSELECT 2;");
        assert!(!ed.redo());
    }

    #[test]
    fn new_edit_clears_redo_stack() {
        let mut ed = QueryEditor::default();
        ed.insert_char('a');
        ed.undo();
        ed.insert_char('b');
        assert_eq!(ed.text(), "b");
        assert!(!ed.redo());
    }

    #[test]
    fn cursor_byte_offset_spans_multiline() {
        let mut ed = QueryEditor::with_text("SELECT 1;\nSELECT 2;", QueryLanguage::Sql);
        ed.cursor_row = 1;
        ed.cursor_col = 3;
        assert_eq!(ed.cursor_byte_offset(), 13);
    }
}
