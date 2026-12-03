//! Cross-platform IPC. v0.1: TCP loopback only. UDS/Named Pipe deferred.

use async_trait::async_trait;
use std::net::SocketAddr;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};
use tokio::sync::Mutex;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("connection closed")]
    Closed,
}

#[async_trait]
pub trait IpcChannel: Send + Sync {
    async fn send(&self, bytes: &[u8]) -> Result<(), IpcError>;
    async fn recv(&self) -> Result<Vec<u8>, IpcError>;
}

pub struct TcpLoopbackChannel {
    stream: Mutex<Option<TcpStream>>,
    peer: SocketAddr,
}

impl TcpLoopbackChannel {
    pub async fn connect(peer: SocketAddr) -> Result<Self, IpcError> {
        let stream = TcpStream::connect(peer).await?;
        Ok(Self {
            stream: Mutex::new(Some(stream)),
            peer,
        })
    }
    pub fn peer(&self) -> SocketAddr {
        self.peer
    }
}

#[async_trait]
impl IpcChannel for TcpLoopbackChannel {
    async fn send(&self, bytes: &[u8]) -> Result<(), IpcError> {
        let mut guard = self.stream.lock().await;
        let stream = guard.as_mut().ok_or(IpcError::Closed)?;
        stream.write_all(bytes).await?;
        stream.flush().await?;
        Ok(())
    }
    async fn recv(&self) -> Result<Vec<u8>, IpcError> {
        let mut guard = self.stream.lock().await;
        let stream = guard.as_mut().ok_or(IpcError::Closed)?;
        let mut buf = vec![0u8; 4096];
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            return Err(IpcError::Closed);
        }
        buf.truncate(n);
        Ok(buf)
    }
}

/// Helper to bind a TcpListener on an ephemeral port and return its address.
pub async fn bind_loopback<A: ToSocketAddrs + Send>(
    addr: A,
) -> Result<(TcpListener, SocketAddr), IpcError> {
    let listener = TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    Ok((listener, local))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tcp_loopback_round_trip() {
        let (listener, addr) = bind_loopback("127.0.0.1:0").await.unwrap();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 5];
            s.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"hello");
        });
        let client = TcpLoopbackChannel::connect(addr).await.unwrap();
        client.send(b"hello").await.unwrap();
        server.await.unwrap();
    }
}
