//! DecisionTicket: async ticket for an in-flight LLM call (spec §4.7).

use std::time::Instant;

use tokio::sync::oneshot;

use crate::engine::kernel::agent_core::backend::LlmResponse;
use crate::engine::kernel::agent_core::error::AgentError;
use crate::engine::kernel::agent_core::LlmBackend;

pub type TicketId = uuid::Uuid;

pub struct DecisionTicket {
    pub id: TicketId,
    pub agent: u32, // bevy Entity.index() — keep it primitive to avoid bevy_ecs dep here
    pub requested_at: Instant,
    handle: oneshot::Receiver<Result<LlmResponse, AgentError>>,
}

impl DecisionTicket {
    /// Spawn the LLM call on the current tokio runtime. Returns a ticket
    /// the caller can poll without blocking.
    pub fn spawn(
        agent: u32,
        backend: std::sync::Arc<dyn LlmBackend>,
        req: crate::engine::kernel::agent_core::LlmRequest,
    ) -> Self {
        let id = TicketId::new_v4();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let res = backend.complete(req).await.map_err(AgentError::Backend);
            let _ = tx.send(res);
        });
        Self {
            id,
            agent,
            requested_at: Instant::now(),
            handle: rx,
        }
    }

    /// Non-blocking attempt to take the result. After this returns Some(_)
    /// the ticket is consumed.
    pub fn try_take(&mut self) -> Option<Result<LlmResponse, AgentError>> {
        match self.handle.try_recv() {
            Ok(res) => Some(res),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => Some(Err(AgentError::Backend(
                crate::engine::kernel::agent_core::LlmError::Cancelled,
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::backend::MockBackend;
    use crate::engine::kernel::agent_core::LlmRequest;
    use std::sync::Arc;

    #[tokio::test]
    async fn ticket_yields_response() {
        let mock = Arc::new(MockBackend::new(vec![LlmResponse {
            content: "ok".into(),
            tool_calls: vec![],
        }]));
        let mut t = DecisionTicket::spawn(
            0,
            mock,
            LlmRequest {
                model: "m".into(),
                messages: vec![],
                tools: vec![],
            },
        );
        // Yield to let the spawned task run.
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let res = t.try_take().expect("ticket should be ready");
        assert_eq!(res.unwrap().content, "ok");
    }
}
