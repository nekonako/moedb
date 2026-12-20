use ratatui::style::{Color, Modifier};

// ── Semantic color system ──────────────────────────────────────────────
// Every color is an ANSI palette slot (never RGB), so the user's terminal
// theme remaps them and the UI follows light/dark themes automatically.
//
// Theory applied:
//  • Semantic tokens — each color owns exactly one meaning, used
//    consistently everywhere:
//      Neutrals (≈60% of the screen): FG/MUTED text hierarchy.
//      ACCENT (≈10%): reserved for INTERACTION only — focus, selection,
//                     active tabs, active panel, cursors.
//      SUCCESS/WARN/ERROR: system state, never decoration.
//  • 60-30-10 rule — the accent is a scarce resource; content keeps neutral
//    colors so interactive elements pop without shouting.
//  • Hierarchy lives in the FOREGROUND, not in heavy background blocks —
//    solid bands flatten hierarchy and read as "dead zones".
//
// Selection is uniform everywhere: `fg(ACCENT)` + REVERSED renders as
// accent background with the terminal's own background color as text —
// a solid, theme-driven chip that never blends into the background.
pub const FG: Color = Color::Reset;        // primary text (terminal default fg)
pub const MUTED: Color = Color::DarkGray;  // secondary text / structure
pub const ACCENT: Color = Color::Cyan;     // interaction: focus & selection
pub const SUCCESS: Color = Color::Green;   // state: ok / connected
pub const WARN: Color = Color::Yellow;     // state: pending / caution
pub const ERROR: Color = Color::Red;       // state: failure

// Selection style token: pair with `fg(ACCENT)` — REVERSED swaps the two,
// yielding accent background + terminal-background text on any theme.
pub const SELECTED_MOD: Modifier = Modifier::REVERSED;

// Opaque panel/popup background = terminal default background (SGR 49).
pub const PANEL_BG: Color = Color::Reset;

// Syntax highlighting
pub const SQL_KEYWORD: Color = Color::Cyan;
pub const SQL_STRING: Color = Color::Green;
pub const SQL_NUMBER: Color = Color::Yellow;
pub const SQL_COMMENT: Color = Color::DarkGray;
pub const SQL_IDENT: Color = Color::Magenta;
pub const BOOL_TRUE: Color = Color::Green;
pub const BOOL_FALSE: Color = Color::Red;
