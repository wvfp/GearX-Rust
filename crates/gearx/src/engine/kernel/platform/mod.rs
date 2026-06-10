//! Cross-platform abstractions. Only `kernel/` may use `#[cfg(target_os=...)]`.

pub mod ipc;
pub mod path;
pub mod app_data;
pub mod tty;

pub use ipc::{IpcChannel, IpcError, TcpLoopbackChannel, bind_loopback};
