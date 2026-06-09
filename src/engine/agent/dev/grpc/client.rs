use std::net::SocketAddr;

pub struct EngineHostGrpcClient {
    _addr: SocketAddr,
}

impl EngineHostGrpcClient {
    pub async fn connect(addr: SocketAddr) -> Result<Self, tonic::transport::Error> {
        Ok(Self { _addr: addr })
    }
}
