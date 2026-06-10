use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use futures_core::Stream;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::StreamExt;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use crate::engine::agent::dev::protocol::{HostCommand, HostEvent};
use crate::engine::agent::dev::HostState;

use super::{
    AgentSummary, ByeRequest, EngineHostServerProto, EngineHostTrait, Event, ListAgentsResponse,
    ListToolsResponse, PromptRequest, ResetRequest, ToolSummary,
};

pub async fn serve(
    state: Arc<HostState>,
    addr: SocketAddr,
) -> Result<(), tonic::transport::Error> {
    let svc = EngineHostSvc { state };
    Server::builder()
        .add_service(EngineHostServerProto::new(svc))
        .serve(addr)
        .await
}

struct EngineHostSvc {
    state: Arc<HostState>,
}

pub type EventStream =
    Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send + 'static>>;

#[tonic::async_trait]
impl EngineHostTrait for EngineHostSvc {
    type PromptStream = EventStream;

    async fn list_agents(
        &self,
        _req: Request<()>,
    ) -> Result<Response<ListAgentsResponse>, Status> {
        let items = self
            .state
            .agents
            .iter()
            .map(|a| AgentSummary {
                id: a.id.clone(),
                name: a.name.clone(),
                backstory: a.backstory.clone(),
            })
            .collect();
        Ok(Response::new(ListAgentsResponse { items }))
    }

    async fn list_tools(
        &self,
        _req: Request<()>,
    ) -> Result<Response<ListToolsResponse>, Status> {
        let items = self
            .state
            .tools
            .iter()
            .map(|t| ToolSummary {
                name: t.name.clone(),
                description: t.description.clone(),
                owner_agent: t.owner_agent.clone().unwrap_or_default(),
            })
            .collect();
        Ok(Response::new(ListToolsResponse { items }))
    }

    async fn prompt(
        &self,
        req: Request<PromptRequest>,
    ) -> Result<Response<Self::PromptStream>, Status> {
        let PromptRequest { agent_id, text } = req.into_inner();
        let cmd = HostCommand::Prompt { agent_id, text };
        let (tx, rx) = mpsc::channel(8);
        let state = self.state.clone();
        tokio::spawn(async move {
            state.dispatch(cmd, tx).await;
        });
        let stream = ReceiverStream::new(rx).map(host_event_to_proto);
        Ok(Response::new(Box::pin(stream)))
    }

    async fn reset(
        &self,
        req: Request<ResetRequest>,
    ) -> Result<Response<()>, Status> {
        let ResetRequest { agent_id } = req.into_inner();
        self.state.histories.lock().await.remove(&agent_id);
        Ok(Response::new(()))
    }

    async fn bye(&self, _req: Request<ByeRequest>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
}

fn host_event_to_proto(ev: HostEvent) -> Result<Event, Status> {
    use HostEvent::*;
    let body = match ev {
        TextDelta { content } => {
            Some(super::event::Body::TextDelta(super::event::TextDelta { content }))
        }
        ToolCall { id, name, args } => {
            let args = serde_json_to_prost_struct(args);
            Some(super::event::Body::ToolCall(super::event::ToolCall {
                id,
                name,
                args,
            }))
        }
        ToolResult { id, name, content } => {
            Some(super::event::Body::ToolResult(super::event::ToolResult {
                id,
                name,
                content,
            }))
        }
        Done { reason } => {
            Some(super::event::Body::Done(super::event::Done { reason }))
        }
        Error { message } => {
            Some(super::event::Body::Error(super::event::Error { message }))
        }
        Agents { items } => Some(super::event::Body::Agents(super::event::Agents {
            items: items
                .into_iter()
                .map(|a| AgentSummary {
                    id: a.id,
                    name: a.name,
                    backstory: a.backstory,
                })
                .collect(),
        })),
        Tools { items } => Some(super::event::Body::Tools(super::event::Tools {
            items: items
                .into_iter()
                .map(|t| ToolSummary {
                    name: t.name,
                    description: t.description,
                    owner_agent: t.owner_agent.unwrap_or_default(),
                })
                .collect(),
        })),
        Bye => None,
    };
    Ok(Event { body })
}

/// Convert a `serde_json::Value` into a `prost_types::Struct`.
///
/// Returns `None` when the value is not a JSON object, matching the
/// proto `optional google.protobuf.Struct` semantics.
fn serde_json_to_prost_struct(v: serde_json::Value) -> Option<::prost_types::Struct> {
    let obj = v.as_object()?;
    let mut fields = std::collections::BTreeMap::new();
    for (k, v) in obj {
        fields.insert(k.clone(), serde_json_to_prost_value(v.clone()));
    }
    Some(::prost_types::Struct { fields })
}

fn serde_json_to_prost_value(v: serde_json::Value) -> ::prost_types::Value {
    use ::prost_types::value::Kind;
    let kind = match v {
        serde_json::Value::Null => Kind::NullValue(0),
        serde_json::Value::Bool(b) => Kind::BoolValue(b),
        serde_json::Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                Kind::NumberValue(f)
            } else {
                Kind::NullValue(0)
            }
        }
        serde_json::Value::String(s) => Kind::StringValue(s),
        serde_json::Value::Array(arr) => Kind::ListValue(::prost_types::ListValue {
            values: arr.into_iter().map(serde_json_to_prost_value).collect(),
        }),
        serde_json::Value::Object(obj) => {
            let mut fields = std::collections::BTreeMap::new();
            for (k, v) in obj {
                fields.insert(k, serde_json_to_prost_value(v));
            }
            Kind::StructValue(::prost_types::Struct { fields })
        }
    };
    ::prost_types::Value { kind: Some(kind) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::agent::dev::protocol::{AgentSummary, ToolSummary};
    use crate::engine::kernel::agent_core::backend::{BackendRegistry, MockBackend};
    use crate::engine::kernel::agent_core::tool::ToolRegistry;
    use crate::engine::kernel::module::Permission;

    #[derive(serde::Deserialize)]
    struct EchoArgs { message: String }
    #[derive(serde::Serialize)]
    struct EchoOut { echoed: String }

    async fn spawn_test_server() -> (SocketAddr, Arc<HostState>) {
        let mut backends = <BackendRegistry as Default>::default();
        backends.register("mock", Arc::new(MockBackend::new(vec![])));

        let mut tools = ToolRegistry::default();
        tools.register_fn::<_, EchoArgs, EchoOut>(
            "echo",
            "Echoes back the provided message.",
            Permission::WorldRead,
            serde_json::json!({"type": "object"}),
            |args: EchoArgs| Ok(EchoOut { echoed: format!("echo:{}", args.message) }),
        );

        let mut state = HostState::new(backends, tools, "mock");
        state.agents = vec![
            AgentSummary {
                id: "test.guide".into(),
                name: "Guide".into(),
                backstory: "A test agent for the gRPC smoke test.".into(),
            },
        ];
        state.tools = vec![
            ToolSummary {
                name: "echo".into(),
                description: "Echoes back the provided message.".into(),
                owner_agent: Some("test.guide".into()),
            },
        ];
        let state = Arc::new(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state_clone = state.clone();
        tokio::spawn(async move {
            let svc = EngineHostSvc { state: state_clone };
            Server::builder()
                .add_service(EngineHostServerProto::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
                .unwrap();
        });

        (addr, state)
    }

    #[tokio::test]
    async fn list_agents_returns_registered() {
        let (addr, _state) = spawn_test_server().await;
        let mut client = super::super::client::EngineHostGrpcClient::connect(addr)
            .await
            .unwrap();
        let agents = client.list_agents().await.unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].id, "test.guide");
        assert_eq!(agents[0].name, "Guide");
    }

    #[tokio::test]
    async fn list_tools_returns_registered() {
        let (addr, _state) = spawn_test_server().await;
        let mut client = super::super::client::EngineHostGrpcClient::connect(addr)
            .await
            .unwrap();
        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        assert_eq!(tools[0].description, "Echoes back the provided message.");
    }
}
