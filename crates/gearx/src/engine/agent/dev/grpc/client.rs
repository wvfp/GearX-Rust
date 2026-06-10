use std::net::SocketAddr;
use std::pin::Pin;

use futures_core::Stream;
use tokio_stream::StreamExt;
use tonic::transport::Channel;
use tonic::{Request, Status};

use super::{
    AgentSummary, EngineHostClientProto, Event, ListToolsResponse, ToolSummary,
};

/// Typed wrapper over the generated `EngineHostClient`. The gRPC
/// counterpart of the Plan 4 `EngineHostClient` (JSON/TCP).
pub struct EngineHostGrpcClient {
    inner: EngineHostClientProto<Channel>,
    addr: SocketAddr,
}

pub type EventStream =
    Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send + 'static>>;

impl EngineHostGrpcClient {
    pub async fn connect(addr: SocketAddr) -> Result<Self, tonic::transport::Error> {
        let url = format!("http://{addr}");
        let inner = EngineHostClientProto::connect(url).await?;
        Ok(Self { inner, addr })
    }

    pub fn addr(&self) -> SocketAddr { self.addr }

    pub async fn list_agents(&mut self) -> Result<Vec<AgentSummary>, Status> {
        let resp = self.inner.list_agents(Request::new(())).await?;
        Ok(resp.into_inner().items)
    }

    pub async fn list_tools(&mut self) -> Result<Vec<ToolSummary>, Status> {
        let resp = self.inner.list_tools(Request::new(())).await?;
        let ListToolsResponse { items } = resp.into_inner();
        Ok(items)
    }

    pub async fn prompt(
        &mut self,
        agent: &str,
        text: &str,
    ) -> Result<EventStream, Status> {
        let req = super::PromptRequest {
            agent_id: agent.to_string(),
            text: text.to_string(),
        };
        let resp = self.inner.prompt(Request::new(req)).await?;
        let inner = resp.into_inner();
        Ok(Box::pin(inner))
    }

    pub async fn reset(&mut self, agent: &str) -> Result<(), Status> {
        let req = super::ResetRequest { agent_id: agent.to_string() };
        self.inner.reset(Request::new(req)).await?;
        Ok(())
    }

    pub async fn bye(&mut self) -> Result<(), Status> {
        self.inner.bye(Request::new(super::ByeRequest {})).await?;
        Ok(())
    }
}

#[allow(dead_code)]
fn _force_stream_ext_in_scope() -> Option<tokio_stream::wrappers::ReceiverStream<Result<Event, Status>>> {
    None
}

impl EngineHostGrpcClient {
    /// Collect the full `Event` stream of a `prompt` into a Vec,
    /// stopping at the first `Done` or `Error`.
    pub async fn prompt_collect(
        &mut self,
        agent: &str,
        text: &str,
    ) -> Result<Vec<Event>, Status> {
        let mut s = self.prompt(agent, text).await?;
        let mut out = Vec::new();
        while let Some(ev) = s.next().await {
            let ev = ev?;
            let is_terminal = matches!(
                ev.body,
                Some(super::event::Body::Done(_)) | Some(super::event::Body::Error(_))
            );
            out.push(ev);
            if is_terminal { break; }
        }
        Ok(out)
    }
}
