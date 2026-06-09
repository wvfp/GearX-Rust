use std::net::SocketAddr;
use std::sync::Arc;

use crate::engine::agent::dev::HostState;

pub async fn serve(_state: Arc<HostState>, _addr: SocketAddr) -> Result<(), tonic::transport::Error> {
    // Skeleton — actual EngineHost service wired in Task 6.7.
    Ok(())
}
