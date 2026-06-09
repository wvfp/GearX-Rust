use std::net::SocketAddr;
use std::sync::Arc;
use tonic::transport::Server;

use crate::engine::agent::dev::HostState;

pub async fn serve(_state: Arc<HostState>, _addr: SocketAddr) -> Result<(), tonic::transport::Error> {
    Server::builder().serve(_addr).await
}
