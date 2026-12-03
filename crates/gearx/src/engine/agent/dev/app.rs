//! TUI application state machine (Plan 4).
//!
//! Pure logic — no ratatui / crossterm dependency. The binary in
//! `src/bin/gearx_tui/main.rs` owns the terminal; here we just maintain
//! the model and produce `AppAction`s in response to inputs / events.

use crate::engine::agent::dev::client::EngineHostClient;
use crate::engine::agent::dev::protocol::{AgentSummary, HostCommand, HostEvent, ToolSummary};

/// One entry in the visible transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptEntry {
    User {
        text: String,
    },
    Assistant {
        text: String,
    },
    ToolCall {
        name: String,
        args: serde_json::Value,
    },
    ToolResult {
        name: String,
        content: String,
    },
    System {
        text: String,
    },
}

/// Things the binary needs to do in response to model changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppAction {
    /// Send a HostCommand over the wire.
    Send(HostCommand),
    /// Quit the TUI.
    Quit,
}

/// State the TUI tracks about the conversation.
pub struct App {
    pub agents: Vec<AgentSummary>,
    pub tools: Vec<ToolSummary>,
    pub selected_agent: usize,
    pub transcript: Vec<TranscriptEntry>,
    pub input: String,
    pub status: String,
    /// True while a `Prompt` round-trip is in flight (gated by Done/Error).
    pub in_flight: bool,
    /// True while a `ListAgents` reply is still pending.
    pub awaiting_agents: bool,
    /// True while a `ListTools` reply is still pending.
    pub awaiting_tools: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            agents: Vec::new(),
            tools: Vec::new(),
            selected_agent: 0,
            transcript: vec![TranscriptEntry::System {
                text: "Connecting…".into(),
            }],
            input: String::new(),
            status: "ready".into(),
            in_flight: false,
            awaiting_agents: true,
            awaiting_tools: true,
        }
    }

    /// Initial commands to issue right after the connection is up.
    pub fn bootstrap(&mut self) -> Vec<AppAction> {
        vec![
            AppAction::Send(HostCommand::ListAgents),
            AppAction::Send(HostCommand::ListTools),
        ]
    }

    /// Handle one HostEvent. Returns actions the caller must take (typically
    /// none, but a `Done` while another `Prompt` is queued can chain).
    pub fn on_host_event(&mut self, ev: HostEvent) -> Vec<AppAction> {
        match ev {
            HostEvent::Agents { items } => {
                self.agents = items;
                self.awaiting_agents = false;
                if self.selected_agent >= self.agents.len() && !self.agents.is_empty() {
                    self.selected_agent = 0;
                }
                self.refresh_status();
                vec![]
            }
            HostEvent::Tools { items } => {
                self.tools = items;
                self.awaiting_tools = false;
                self.refresh_status();
                vec![]
            }
            HostEvent::TextDelta { content } => {
                self.transcript
                    .push(TranscriptEntry::Assistant { text: content });
                vec![]
            }
            HostEvent::ToolCall { name, args, .. } => {
                self.transcript
                    .push(TranscriptEntry::ToolCall { name, args });
                vec![]
            }
            HostEvent::ToolResult { name, content, .. } => {
                self.transcript
                    .push(TranscriptEntry::ToolResult { name, content });
                vec![]
            }
            HostEvent::Done { reason } => {
                self.in_flight = false;
                self.status = format!("done: {reason}");
                vec![]
            }
            HostEvent::Error { message } => {
                self.in_flight = false;
                self.status = format!("error: {message}");
                self.transcript
                    .push(TranscriptEntry::System { text: message });
                vec![]
            }
            HostEvent::Bye => {
                self.status = "disconnected".into();
                vec![AppAction::Quit]
            }
        }
    }

    /// Handle one input key. `key` is a string the binary normalizes
    /// (e.g. `"enter"`, `"backspace"`, `"up"`, `"down"`, `"esc"`,
    /// `"ctrl-c"`, or a single grapheme).
    pub fn on_key(&mut self, key: &str) -> Vec<AppAction> {
        match key {
            "esc" | "ctrl-c" => vec![AppAction::Quit],
            "enter" => self.submit_input(),
            "backspace" => {
                self.input.pop();
                vec![]
            }
            "up" => {
                if self.selected_agent > 0 {
                    self.selected_agent -= 1;
                }
                vec![]
            }
            "down" => {
                if self.selected_agent + 1 < self.agents.len() {
                    self.selected_agent += 1;
                }
                vec![]
            }
            other => {
                // Any other "key" is treated as a literal grapheme.
                if other.chars().count() == 1 && !other.is_empty() {
                    self.input.push_str(other);
                }
                vec![]
            }
        }
    }

    fn submit_input(&mut self) -> Vec<AppAction> {
        if self.in_flight {
            return vec![];
        }
        let text = self.input.trim().to_string();
        if text.is_empty() {
            return vec![];
        }
        let Some(agent) = self.agents.get(self.selected_agent).cloned() else {
            self.status = "no agent selected".into();
            return vec![];
        };
        self.transcript
            .push(TranscriptEntry::User { text: text.clone() });
        self.input.clear();
        self.in_flight = true;
        self.status = format!("→ {}", agent.id);
        vec![AppAction::Send(HostCommand::Prompt {
            agent_id: agent.id,
            text,
        })]
    }

    fn refresh_status(&mut self) {
        if self.in_flight {
            return; // preserve the "→ agent" status
        }
        let agent_name = self
            .agents
            .get(self.selected_agent)
            .map(|a| a.name.as_str())
            .unwrap_or("(none)");
        let n_agents = self.agents.len();
        let n_tools = self.tools.len();
        self.status = format!("{n_agents} agents · {n_tools} tools · selected: {agent_name}");
    }
}

/// Async glue: pump `EngineHostClient::recv_event` into an `App` over an
/// mpsc channel. The TUI binary spawns this; the render loop polls the
/// receiver.
pub mod pump {
    use super::*;
    use crate::engine::kernel::platform::ipc::IpcError;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    /// Events the binary can handle on the render thread.
    #[derive(Debug, Clone)]
    pub enum AppEvent {
        HostEvent(HostEvent),
        /// The host connection dropped.
        Closed,
    }

    /// Spawn the pump. `client` is wrapped in a `Mutex` so the task can
    /// also send commands issued by the render thread (Enter → Prompt).
    pub fn spawn_pump(
        client: Arc<Mutex<EngineHostClient>>,
        tx: tokio::sync::mpsc::UnboundedSender<AppEvent>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                let ev = {
                    let mut c = client.lock().await;
                    c.recv_event().await
                };
                match ev {
                    Ok(he) => {
                        if tx.send(AppEvent::HostEvent(he.clone())).is_err() {
                            return; // render side dropped
                        }
                        if matches!(he, HostEvent::Bye) {
                            let _ = tx.send(AppEvent::Closed);
                            return;
                        }
                    }
                    Err(IpcError::Closed) => {
                        let _ = tx.send(AppEvent::Closed);
                        return;
                    }
                    Err(IpcError::Io(e)) => {
                        let _ = tx.send(AppEvent::HostEvent(HostEvent::Error {
                            message: format!("io: {e}"),
                        }));
                        let _ = tx.send(AppEvent::Closed);
                        return;
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_app_is_in_bootstrap_state() {
        let app = App::new();
        assert!(app.awaiting_agents);
        assert!(app.awaiting_tools);
        assert!(!app.in_flight);
        assert_eq!(app.agents.len(), 0);
    }

    #[test]
    fn bootstrap_sends_list_agents_and_list_tools() {
        let mut app = App::new();
        let actions = app.bootstrap();
        assert_eq!(actions.len(), 2);
        assert!(matches!(
            actions[0],
            AppAction::Send(HostCommand::ListAgents)
        ));
        assert!(matches!(
            actions[1],
            AppAction::Send(HostCommand::ListTools)
        ));
    }

    #[test]
    fn agents_event_populates_and_unblocks() {
        let mut app = App::new();
        let _ = app.on_host_event(HostEvent::Agents {
            items: vec![AgentSummary {
                id: "guide".into(),
                name: "Guide".into(),
                backstory: "help".into(),
            }],
        });
        assert_eq!(app.agents.len(), 1);
        assert!(!app.awaiting_agents);
        assert_eq!(app.selected_agent, 0);
    }

    #[test]
    fn tools_event_populates_and_unblocks() {
        let mut app = App::new();
        let _ = app.on_host_event(HostEvent::Tools { items: vec![] });
        assert!(!app.awaiting_tools);
    }

    #[test]
    fn text_delta_appends_assistant_entry() {
        let mut app = App::new();
        let _ = app.on_host_event(HostEvent::TextDelta {
            content: "hi".into(),
        });
        let last = app.transcript.last().unwrap();
        assert_eq!(*last, TranscriptEntry::Assistant { text: "hi".into() });
    }

    #[test]
    fn tool_call_then_result_appends_in_order() {
        let mut app = App::new();
        let before = app.transcript.len();
        let _ = app.on_host_event(HostEvent::ToolCall {
            id: "c1".into(),
            name: "echo".into(),
            args: serde_json::json!({"x": 1}),
        });
        let _ = app.on_host_event(HostEvent::ToolResult {
            id: "c1".into(),
            name: "echo".into(),
            content: "out".into(),
        });
        assert_eq!(app.transcript.len(), before + 2);
        assert!(matches!(
            app.transcript[before],
            TranscriptEntry::ToolCall { .. }
        ));
        assert!(matches!(
            app.transcript[before + 1],
            TranscriptEntry::ToolResult { .. }
        ));
    }

    #[test]
    fn done_event_clears_in_flight() {
        let mut app = App::new();
        app.in_flight = true;
        let _ = app.on_host_event(HostEvent::Done {
            reason: "stop".into(),
        });
        assert!(!app.in_flight);
        assert!(app.status.contains("stop"));
    }

    #[test]
    fn error_event_pushes_system_entry_and_clears_in_flight() {
        let mut app = App::new();
        app.in_flight = true;
        let _ = app.on_host_event(HostEvent::Error {
            message: "boom".into(),
        });
        assert!(!app.in_flight);
        assert!(matches!(
            app.transcript.last().unwrap(),
            TranscriptEntry::System { .. }
        ));
    }

    #[test]
    fn bye_event_asks_to_quit() {
        let mut app = App::new();
        let actions = app.on_host_event(HostEvent::Bye);
        assert_eq!(actions, vec![AppAction::Quit]);
    }

    #[test]
    fn esc_and_ctrl_c_quit() {
        let mut app = App::new();
        assert_eq!(app.on_key("esc"), vec![AppAction::Quit]);
        let mut app = App::new();
        assert_eq!(app.on_key("ctrl-c"), vec![AppAction::Quit]);
    }

    #[test]
    fn backspace_pops_last_grapheme() {
        let mut app = App::new();
        app.input = "ab".into();
        let _ = app.on_key("backspace");
        assert_eq!(app.input, "a");
    }

    #[test]
    fn up_down_change_selected_agent() {
        let mut app = App::new();
        app.agents = vec![
            AgentSummary {
                id: "a".into(),
                name: "A".into(),
                backstory: "".into(),
            },
            AgentSummary {
                id: "b".into(),
                name: "B".into(),
                backstory: "".into(),
            },
        ];
        let _ = app.on_key("down");
        assert_eq!(app.selected_agent, 1);
        let _ = app.on_key("down");
        assert_eq!(app.selected_agent, 1); // already at end
        let _ = app.on_key("up");
        assert_eq!(app.selected_agent, 0);
    }

    #[test]
    fn enter_submits_and_marks_in_flight() {
        let mut app = App::new();
        app.agents = vec![AgentSummary {
            id: "guide".into(),
            name: "Guide".into(),
            backstory: "".into(),
        }];
        app.input = "  hi  ".into();
        let actions = app.on_key("enter");
        assert!(app.in_flight);
        assert!(app.input.is_empty());
        assert_eq!(actions.len(), 1);
        match &actions[0] {
            AppAction::Send(HostCommand::Prompt { agent_id, text }) => {
                assert_eq!(agent_id, "guide");
                assert_eq!(text, "hi");
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
        // The user message was also pushed to the transcript.
        assert!(
            matches!(app.transcript.last().unwrap(), TranscriptEntry::User { text } if text == "hi")
        );
    }

    #[test]
    fn enter_without_agents_is_no_op() {
        let mut app = App::new();
        app.input = "hi".into();
        let actions = app.on_key("enter");
        assert!(actions.is_empty());
        assert_eq!(app.input, "hi"); // not consumed
        assert!(app.status.contains("no agent"));
    }

    #[test]
    fn enter_while_in_flight_is_ignored() {
        let mut app = App::new();
        app.agents = vec![AgentSummary {
            id: "guide".into(),
            name: "Guide".into(),
            backstory: "".into(),
        }];
        app.in_flight = true;
        app.input = "hi".into();
        let actions = app.on_key("enter");
        assert!(actions.is_empty());
    }

    #[test]
    fn multi_turn_accumulates_transcript() {
        let mut app = App::new();
        app.agents = vec![AgentSummary {
            id: "guide".into(),
            name: "Guide".into(),
            backstory: "".into(),
        }];
        let before = app.transcript.len();

        // Turn 1
        app.input = "hi".into();
        let _ = app.on_key("enter");
        let _ = app.on_host_event(HostEvent::TextDelta {
            content: "hello".into(),
        });
        let _ = app.on_host_event(HostEvent::Done {
            reason: "stop".into(),
        });

        // Turn 2
        app.input = "bye".into();
        let _ = app.on_key("enter");
        let _ = app.on_host_event(HostEvent::TextDelta {
            content: "see ya".into(),
        });
        let _ = app.on_host_event(HostEvent::Done {
            reason: "stop".into(),
        });

        // 4 user/assistant entries appended after `before`.
        assert_eq!(app.transcript.len(), before + 4);
        assert!(matches!(
            app.transcript[before],
            TranscriptEntry::User { .. }
        ));
        assert!(matches!(
            app.transcript[before + 1],
            TranscriptEntry::Assistant { .. }
        ));
        assert!(matches!(
            app.transcript[before + 2],
            TranscriptEntry::User { .. }
        ));
        assert!(matches!(
            app.transcript[before + 3],
            TranscriptEntry::Assistant { .. }
        ));
    }
}
