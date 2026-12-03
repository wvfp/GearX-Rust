//! `gearx-tui` — interactive TUI client for the GearX EngineHost (Plan 4).
//!
//! Connects to a running EngineHost over TCP, lists Agents and Tools,
//! lets the user pick an Agent and chat with it. Renders with `ratatui`.
//!
//! Usage:
//!   gearx-tui --connect 127.0.0.1:55555
//!   GEARX_ENGINE_HOST=127.0.0.1:55555 gearx-tui

use std::env;
use std::io::{self, Stdout};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use gearx::engine::agent::dev::app::{pump, App, AppAction, TranscriptEntry};
use gearx::engine::agent::dev::client::EngineHostClient;
use gearx::engine::agent::dev::protocol::HostCommand;
use gearx::engine::kernel::platform::ipc::TcpLoopbackChannel;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};
use ratatui::Terminal;
use tokio::sync::mpsc;
use tokio::sync::Mutex;

type Term = Terminal<CrosstermBackend<Stdout>>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let addr = resolve_connect_addr()?;
    eprintln!("gearx-tui: connecting to {addr}");

    let channel = TcpLoopbackChannel::connect(addr.parse()?)
        .await
        .with_context(|| format!("connect to {addr}"))?;
    let client = Arc::new(Mutex::new(EngineHostClient::connect(channel).await?));

    // Run the host protocol on a worker task; the render thread polls
    // the resulting mpsc for events.
    let (tx, mut rx) = mpsc::unbounded_channel::<pump::AppEvent>();
    let _pump_handle = pump::spawn_pump(client.clone(), tx);

    // Bootstrap: ask the host for the initial Agents + Tools lists.
    {
        let c = client.lock().await;
        for action in vec![HostCommand::ListAgents, HostCommand::ListTools] {
            c.send_command(action)
                .await
                .context("send bootstrap command")?;
        }
    }

    let mut app = App::new();
    // Drop the initial "Connecting…" System entry — the bootstrap is done.
    app.transcript.clear();
    app.transcript.push(TranscriptEntry::System {
        text: format!("Connected to {addr}"),
    });

    let mut terminal = setup_terminal()?;
    let result = run_loop(&mut terminal, &mut app, &mut rx, client.clone()).await;
    restore_terminal(&mut terminal)?;
    result
}

async fn run_loop(
    terminal: &mut Term,
    app: &mut App,
    rx: &mut mpsc::UnboundedReceiver<pump::AppEvent>,
    client: Arc<Mutex<EngineHostClient>>,
) -> anyhow::Result<()> {
    let tick = Duration::from_millis(50);
    loop {
        // Drain all pending host events without blocking.
        while let Ok(ev) = rx.try_recv() {
            match ev {
                pump::AppEvent::HostEvent(he) => {
                    for action in app.on_host_event(he) {
                        if matches!(action, AppAction::Quit) {
                            return Ok(());
                        }
                    }
                }
                pump::AppEvent::Closed => return Ok(()),
            }
        }

        terminal.draw(|f| render(f, app))?;

        if event::poll(tick)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    if let Some(k) = normalize_key(&key) {
                        for action in app.on_key(&k) {
                            match action {
                                AppAction::Send(cmd) => {
                                    let c = client.lock().await;
                                    c.send_command(cmd).await.context("send command")?;
                                }
                                AppAction::Quit => return Ok(()),
                            }
                        }
                    }
                }
            }
        }
    }
}

fn setup_terminal() -> anyhow::Result<Term> {
    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, EnableMouseCapture)?;
    Ok(Terminal::new(CrosstermBackend::new(out))?)
}

fn restore_terminal(term: &mut Term) -> anyhow::Result<()> {
    disable_raw_mode().ok();
    execute!(
        term.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )
    .ok();
    term.show_cursor().ok();
    Ok(())
}

/// Map a crossterm `KeyEvent` to the string vocabulary `App::on_key` expects.
fn normalize_key(key: &KeyEvent) -> Option<String> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        if let KeyCode::Char('c') = key.code {
            return Some("ctrl-c".into());
        }
    }
    match key.code {
        KeyCode::Enter => Some("enter".into()),
        KeyCode::Backspace => Some("backspace".into()),
        KeyCode::Esc => Some("esc".into()),
        KeyCode::Up => Some("up".into()),
        KeyCode::Down => Some("down".into()),
        KeyCode::Char(c) => Some(c.to_string()),
        _ => None,
    }
}

fn resolve_connect_addr() -> anyhow::Result<String> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--connect" || arg == "-c" {
            if let Some(v) = args.next() {
                return Ok(v);
            }
        } else if let Some(rest) = arg.strip_prefix("--connect=") {
            return Ok(rest.to_string());
        }
    }
    if let Ok(v) = env::var("GEARX_ENGINE_HOST") {
        return Ok(v);
    }
    anyhow::bail!(
        "no --connect <addr> given and GEARX_ENGINE_HOST is unset.\n\
         usage: gearx-tui --connect 127.0.0.1:55555"
    );
}

// ---------- rendering ----------

fn render(f: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // status
            Constraint::Min(5),    // main split
            Constraint::Length(3), // input
        ])
        .split(f.area());

    render_status(f, app, chunks[0]);

    let main = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(35), // agents + tools
            Constraint::Percentage(65), // transcript
        ])
        .split(chunks[1]);
    render_sidebar(f, app, main[0]);
    render_transcript(f, app, main[1]);

    render_input(f, app, chunks[2]);
}

fn render_status(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let p = Paragraph::new(app.status.as_str())
        .block(Block::default().borders(Borders::ALL).title(" status "))
        .style(Style::default().fg(Color::Cyan));
    f.render_widget(p, area);
}

fn render_sidebar(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(60), // agents
            Constraint::Percentage(40), // tools
        ])
        .split(area);

    let agent_items: Vec<ListItem> = app
        .agents
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let style = if i == app.selected_agent {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let line = Line::from(vec![
                Span::styled(format!("{} ", a.id), style),
                Span::raw(format!("({})", a.name)),
            ]);
            ListItem::new(line)
        })
        .collect();
    let agents = List::new(agent_items).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" agents (↑/↓) "),
    );
    f.render_widget(agents, chunks[0]);

    let tool_items: Vec<ListItem> = app
        .tools
        .iter()
        .map(|t| ListItem::new(Line::from(t.name.clone())))
        .collect();
    let tools =
        List::new(tool_items).block(Block::default().borders(Borders::ALL).title(" tools "));
    f.render_widget(tools, chunks[1]);
}

fn render_transcript(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    for entry in &app.transcript {
        match entry {
            TranscriptEntry::User { text } => {
                lines.push(Line::from(vec![
                    Span::styled("▶ ", Style::default().fg(Color::Green)),
                    Span::raw(text),
                ]));
            }
            TranscriptEntry::Assistant { text } => {
                lines.push(Line::from(vec![
                    Span::styled("◀ ", Style::default().fg(Color::Blue)),
                    Span::raw(text),
                ]));
            }
            TranscriptEntry::ToolCall { name, args } => {
                lines.push(Line::from(vec![
                    Span::styled("⚙ ", Style::default().fg(Color::Magenta)),
                    Span::raw(format!("call {name}({args})")),
                ]));
            }
            TranscriptEntry::ToolResult { name, content } => {
                lines.push(Line::from(vec![
                    Span::styled("  ↳ ", Style::default().fg(Color::Magenta)),
                    Span::raw(format!("{name} → {content}")),
                ]));
            }
            TranscriptEntry::System { text } => {
                lines.push(Line::from(Span::styled(
                    format!("· {text}"),
                    Style::default().fg(Color::DarkGray),
                )));
            }
        }
        lines.push(Line::from(""));
    }
    let p = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(" transcript "))
        .wrap(Wrap { trim: false })
        .scroll((u16::MAX, 0)); // bottom-align: ratatui auto-clips to area
    f.render_widget(p, area);
}

fn render_input(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let title = if app.in_flight {
        " input (busy) "
    } else {
        " input "
    };
    let p = Paragraph::new(app.input.as_str())
        .block(Block::default().borders(Borders::ALL).title(title))
        .style(Style::default().fg(Color::White));
    f.render_widget(p, area);
}
