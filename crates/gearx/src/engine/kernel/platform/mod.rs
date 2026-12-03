//! Cross-platform abstractions. Only `kernel/` may use `#[cfg(target_os=...)]`.

pub mod app_data;
pub mod ipc;
pub mod path;
pub mod tty;

pub use ipc::{bind_loopback, IpcChannel, IpcError, TcpLoopbackChannel};
