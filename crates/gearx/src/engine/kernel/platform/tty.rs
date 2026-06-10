//! TTY detection. Used to decide TUI vs plain CLI on Android.

#[cfg(unix)]
pub fn is_stdin_tty() -> bool {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    // SAFETY: isatty() is async-signal-safe and only inspects the fd.
    unsafe { libc::isatty(fd) != 0 }
}

#[cfg(unix)]
pub fn is_stdout_tty() -> bool {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdout().as_raw_fd();
    // SAFETY: same as is_stdin_tty.
    unsafe { libc::isatty(fd) != 0 }
}

#[cfg(windows)]
pub fn is_stdin_tty() -> bool {
    // Best-effort: assume console. Plan 1+ may refine with windows-sys.
    true
}

#[cfg(windows)]
pub fn is_stdout_tty() -> bool {
    true
}

pub fn is_tty() -> bool {
    is_stdin_tty() && is_stdout_tty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_tty_returns_bool() {
        let _ = is_tty();
    }
}
