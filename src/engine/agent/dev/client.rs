//! `EngineHostClient`: typed async client for the TUI.
//!
//! Wraps a boxed `IpcChannel` plus a read buffer, and exposes a clean
//! `send_command` / `recv_event` API that hides the length-delimited
//! JSON framing.

use crate::engine::agent::dev::protocol::{
    decode_frame, encode_frame, HostCommand, HostEvent,
};
use crate::engine::kernel::platform::ipc::{IpcChannel, IpcError};

pub struct EngineHostClient {
    channel: Box<dyn IpcChannel>,
    read_buf: Vec<u8>,
}

impl EngineHostClient {
    /// Build a client that talks to the given channel (typically
    /// `TcpLoopbackChannel::connect`).
    pub async fn connect<C: IpcChannel + 'static>(c: C) -> Result<Self, IpcError> {
        Ok(Self {
            channel: Box::new(c),
            read_buf: Vec::new(),
        })
    }

    /// Build a client from an already-boxed channel. Useful in tests where
    /// the channel is a mock.
    pub fn from_boxed(c: Box<dyn IpcChannel>) -> Self {
        Self {
            channel: c,
            read_buf: Vec::new(),
        }
    }

    pub async fn send_command(&self, cmd: HostCommand) -> Result<(), IpcError> {
        let v = serde_json::to_value(&cmd).expect("serialize HostCommand");
        let frame = encode_frame(&v);
        self.channel.send(&frame).await
    }

    /// Block until the next `HostEvent` arrives.
    pub async fn recv_event(&mut self) -> Result<HostEvent, IpcError> {
        loop {
            if let Ok((v, consumed)) = decode_frame(&self.read_buf) {
                self.read_buf.drain(..consumed);
                return Ok(serde_json::from_value(v).expect("valid HostEvent JSON"));
            }
            let chunk = self.channel.recv().await?;
            self.read_buf.extend_from_slice(&chunk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::agent::dev::protocol::{encode_frame, AgentSummary, HostEvent};
    use async_trait::async_trait;
    use parking_lot::Mutex;
    use std::sync::Arc;

    /// In-memory IpcChannel that consumes pre-scripted outbound chunks
    /// (so we can test what the client *sent*) and yields pre-scripted
    /// inbound chunks (so we can test what the client *reads*).
    struct ScriptedChannel {
        outbound: Arc<Mutex<Vec<Vec<u8>>>>,
        inbound: Mutex<std::collections::VecDeque<Vec<u8>>>,
    }

    impl ScriptedChannel {
        fn new(inbound: Vec<Vec<u8>>) -> Self {
            Self {
                outbound: Arc::new(Mutex::new(Vec::new())),
                inbound: Mutex::new(inbound.into()),
            }
        }
        fn outbound(&self) -> Vec<Vec<u8>> {
            self.outbound.lock().clone()
        }
    }

    #[async_trait]
    impl IpcChannel for ScriptedChannel {
        async fn send(&self, bytes: &[u8]) -> Result<(), IpcError> {
            self.outbound.lock().push(bytes.to_vec());
            Ok(())
        }
        async fn recv(&self) -> Result<Vec<u8>, IpcError> {
            self.inbound
                .lock()
                .pop_front()
                .ok_or(IpcError::Closed)
        }
    }

    #[tokio::test]
    async fn send_command_emits_encoded_frame() {
        let chan = ScriptedChannel::new(vec![]);
        let outbound = chan.outbound.clone();
        let client = EngineHostClient::from_boxed(Box::new(chan));
        client
            .send_command(HostCommand::ListAgents)
            .await
            .unwrap();
        let sent = outbound.lock();
        assert_eq!(sent.len(), 1);
        // The frame is `len:u32 BE || json`. Strip the prefix and parse.
        let raw = &sent[0];
        assert!(raw.len() >= 4);
        let len = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        assert_eq!(raw.len(), 4 + len);
        let v: serde_json::Value = serde_json::from_slice(&raw[4..]).unwrap();
        assert_eq!(v["type"], "list_agents");
    }

    #[tokio::test]
    async fn recv_event_decodes_one_frame() {
        // Pre-encode a "fake" reply the server would have sent.
        let frame = encode_frame(&serde_json::to_value(&HostEvent::Agents {
            items: vec![AgentSummary {
                id: "guide".into(),
                name: "Guide".into(),
                backstory: "help".into(),
            }],
        }).unwrap());
        let chan = ScriptedChannel::new(vec![frame]);
        let mut client = EngineHostClient::from_boxed(Box::new(chan));
        let ev = client.recv_event().await.unwrap();
        match ev {
            HostEvent::Agents { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].id, "guide");
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[tokio::test]
    async fn recv_event_chunks_across_reads() {
        // First read returns half the frame; the second read returns the
        // rest. The client must buffer correctly.
        let frame = encode_frame(&serde_json::json!({"type": "bye"}));
        let split_at = 4 + (frame.len() - 4) / 2;
        let part1 = frame[..split_at].to_vec();
        let part2 = frame[split_at..].to_vec();
        let chan = ScriptedChannel::new(vec![part1, part2]);
        let mut client = EngineHostClient::from_boxed(Box::new(chan));
        let ev = client.recv_event().await.unwrap();
        assert!(matches!(ev, HostEvent::Bye));
    }

    #[tokio::test]
    async fn recv_event_eofs_when_channel_closes() {
        // No inbound chunks → `recv` returns `Closed`.
        let chan = ScriptedChannel::new(vec![]);
        let mut client = EngineHostClient::from_boxed(Box::new(chan));
        let r = client.recv_event().await;
        assert!(matches!(r, Err(IpcError::Closed)));
    }
}
