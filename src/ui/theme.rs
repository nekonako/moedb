use ratatui::style::Color;

pub const FG: Color = Color::White;
pub const MUTED: Color = Color::DarkGray;
pub const ACCENT: Color = Color::Cyan;
pub const SUCCESS: Color = Color::Green;
pub const WARN: Color = Color::Yellow;
pub const ERROR: Color = Color::Red;
pub const SELECTED_BG: Color = Color::Rgb(45, 52, 64);
pub const CELL_SELECTED_BG: Color = Color::Rgb(36, 92, 118);
pub const ACTIVE_LINE_BG: Color = Color::Rgb(32, 36, 44);
pub const MODAL_BG: Color = Color::Rgb(24, 28, 36);

// Syntax highlighting
pub const SQL_KEYWORD: Color = Color::Cyan;
pub const SQL_STRING: Color = Color::Green;
pub const SQL_NUMBER: Color = Color::Yellow;
pub const SQL_COMMENT: Color = Color::DarkGray;
pub const SQL_IDENT: Color = Color::Magenta;
pub const BOOL_TRUE: Color = Color::Green;
pub const BOOL_FALSE: Color = Color::Red;
