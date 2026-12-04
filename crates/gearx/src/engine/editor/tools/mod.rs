//! E1.11 — editor viewport tools (select / move).

pub mod move_tool;
pub mod select;

/// Active viewport tool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolMode {
    #[default]
    Select,
    Move,
}

impl ToolMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Move => "Move",
        }
    }
}
