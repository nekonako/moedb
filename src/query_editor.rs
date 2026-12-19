// src/query_editor.rs

#[derive(Debug, Clone)]
pub struct QueryEditor {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
}

impl Default for QueryEditor {
    fn default() -> Self {
        Self {
            lines: vec![String::new()],
            cursor_row: 0,
            cursor_col: 0,
        }
    }
}

impl QueryEditor {
    fn byte_index(line: &str, col: usize) -> usize {
        line.char_indices()
            .nth(col)
            .map(|(index, _)| index)
            .unwrap_or(line.len())
    }

    /// Returns the complete SQL text.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Clears the editor and resets the cursor.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.lines.push(String::new());

        self.cursor_row = 0;
        self.cursor_col = 0;
    }

    pub fn insert_char(&mut self, ch: char) {
        let line = &mut self.lines[self.cursor_row];
        let index = Self::byte_index(line, self.cursor_col);

        line.insert(index, ch);
        self.cursor_col += 1;
    }

    pub fn insert_newline(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let index = Self::byte_index(line, self.cursor_col);

        let remaining = line.split_off(index);

        self.lines.insert(self.cursor_row + 1, remaining);

        self.cursor_row += 1;
        self.cursor_col = 0;
    }

    pub fn backspace(&mut self) {
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];

            let start = Self::byte_index(line, self.cursor_col - 1);
            let end = Self::byte_index(line, self.cursor_col);

            line.replace_range(start..end, "");
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            let current = self.lines.remove(self.cursor_row);

            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();

            self.lines[self.cursor_row].push_str(&current);
        }
    }

    pub fn delete(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let length = line.chars().count();

        if self.cursor_col < length {
            let start = Self::byte_index(line, self.cursor_col);
            let end = Self::byte_index(line, self.cursor_col + 1);

            line.replace_range(start..end, "");
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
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
        let length = self.lines[self.cursor_row].chars().count();

        if self.cursor_col < length {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;

            self.cursor_col = self.cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;

            self.cursor_col = self.cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_home(&mut self) {
        self.cursor_col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_col = self.lines[self.cursor_row].chars().count();
    }
}
