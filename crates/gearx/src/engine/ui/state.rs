//! Game-level state machine. The default graph wires the typical
//! "main menu ↔ playing ↔ paused → game over" loop. Apps can add
//! their own transitions; `Quit` is intentionally a sink state —
//! callers usually want to exit the process directly.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppState {
    Loading,
    MainMenu,
    Playing,
    Paused,
    GameOver,
    Settings,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppStateTransition {
    pub from: AppState,
    pub to: AppState,
    /// Symbolic event name, e.g. `"click_start"`, `"player_died"`.
    pub on: String,
}

/// A small FSM: holds the current state, a list of named transitions,
/// and a history stack for "back" buttons.
#[derive(Resource, Debug)]
pub struct AppStateMachine {
    pub current: AppState,
    pub transitions: Vec<AppStateTransition>,
    pub history: Vec<AppState>,
}

impl Default for AppStateMachine {
    fn default() -> Self {
        Self {
            current: AppState::Loading,
            transitions: vec![
                AppStateTransition {
                    from: AppState::Loading,
                    to: AppState::MainMenu,
                    on: "init_done".into(),
                },
                AppStateTransition {
                    from: AppState::MainMenu,
                    to: AppState::Playing,
                    on: "click_start".into(),
                },
                AppStateTransition {
                    from: AppState::Playing,
                    to: AppState::Paused,
                    on: "click_pause".into(),
                },
                AppStateTransition {
                    from: AppState::Paused,
                    to: AppState::Playing,
                    on: "click_resume".into(),
                },
                AppStateTransition {
                    from: AppState::Playing,
                    to: AppState::GameOver,
                    on: "player_died".into(),
                },
                AppStateTransition {
                    from: AppState::GameOver,
                    to: AppState::MainMenu,
                    on: "click_back".into(),
                },
                AppStateTransition {
                    from: AppState::Paused,
                    to: AppState::MainMenu,
                    on: "click_back".into(),
                },
            ],
            history: Vec::new(),
        }
    }
}

impl AppStateMachine {
    /// Fire `event`; if a matching transition exists, take it and
    /// return the new state. Returns `None` and leaves the state
    /// untouched if the event is not a valid transition from
    /// `current`.
    pub fn transition(&mut self, event: &str) -> Option<AppState> {
        let next = self
            .transitions
            .iter()
            .find(|t| t.from == self.current && t.on == event)
            .map(|t| t.to)?;
        self.history.push(self.current);
        self.current = next;
        Some(next)
    }

    /// `true` if `event` would cause a transition from `current`.
    pub fn can_transition(&self, event: &str) -> bool {
        self.transitions
            .iter()
            .any(|t| t.from == self.current && t.on == event)
    }

    /// Pop the most recent history entry and restore it. Returns
    /// `None` if the history is empty.
    pub fn pop_history(&mut self) -> Option<AppState> {
        let prev = self.history.pop()?;
        self.current = prev;
        Some(prev)
    }
}
