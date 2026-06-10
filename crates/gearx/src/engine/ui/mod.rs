//! 2D UI framework. Widgets are ECS components; layout / render / event
//! handling are pure functions over the world's component set.
//!
//! Layering: UI is an **overlay pass** drawn after the 3D / 2D scene.
//! Widgets hold a callback (`Box<dyn FnMut(&mut World) + Send + Sync>`)
//! that runs arbitrary business logic, so the UI layer never knows
//! whether the app is 2D, 3D, or hybrid.

mod component;
mod event;
mod layout;
mod render;
mod state;
mod theme;

// Re-export the type names from each submodule at the top level so
// callers can write `gearx::engine::ui::AppState` instead of reaching
// into private submodules.
pub use component::{UiButton, UiLabel, UiNode, UiPanel, UiSlider};
pub use event::{UiEvent, UiEventQueue};
pub use layout::{compute_anchored_rect, Rect, UiAnchor};
pub use render::UiRenderer;
pub use state::{AppState, AppStateMachine, AppStateTransition};
pub use theme::UiTheme;
