//! MemoryStore: short-term RingBuffer + pluggable LongTermStore.

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crate::engine::kernel::agent_core::error::AgentError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub role: String,
    pub content: String,
    #[serde(skip, default = "Instant::now")]
    pub ts: Instant,
    pub tags: SmallVec<String, 4>,
}

pub trait LongTermStore: Send + Sync {
    fn append(&self, agent_id: &str, entry: &MemoryEntry) -> Result<(), AgentError>;
    fn recall(&self, agent_id: &str, query: &str, k: usize)
        -> Result<Vec<MemoryEntry>, AgentError>;
}

pub struct NoopLongTermStore;
impl LongTermStore for NoopLongTermStore {
    fn append(&self, _: &str, _: &MemoryEntry) -> Result<(), AgentError> {
        Ok(())
    }
    fn recall(&self, _: &str, _: &str, _: usize) -> Result<Vec<MemoryEntry>, AgentError> {
        Ok(Vec::new())
    }
}

pub struct MemoryStore {
    pub short: RwLock<VecDeque<MemoryEntry>>,
    pub long: Option<Arc<dyn LongTermStore>>,
    pub capacity: usize,
}

impl std::fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryStore")
            .field("short_len", &self.short.read().len())
            .field("long", &self.long.as_ref().map(|_| "<dyn LongTermStore>"))
            .field("capacity", &self.capacity)
            .finish()
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::with_capacity(32, None)
    }
}

impl MemoryStore {
    pub fn with_capacity(cap: usize, long: Option<Arc<dyn LongTermStore>>) -> Self {
        Self {
            short: RwLock::new(VecDeque::with_capacity(cap)),
            long,
            capacity: cap,
        }
    }

    pub fn push(&self, entry: MemoryEntry) {
        let mut q = self.short.write();
        if q.len() == self.capacity {
            q.pop_front();
        }
        q.push_back(entry);
    }

    pub fn recent(&self, k: usize) -> Vec<MemoryEntry> {
        let q = self.short.read();
        q.iter()
            .rev()
            .take(k)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }

    pub fn persist(&self, agent_id: &str, entry: &MemoryEntry) -> Result<(), AgentError> {
        if let Some(lt) = &self.long {
            lt.append(agent_id, entry)?;
        }
        Ok(())
    }

    pub fn recall(
        &self,
        agent_id: &str,
        query: &str,
        k: usize,
    ) -> Result<Vec<MemoryEntry>, AgentError> {
        match &self.long {
            Some(lt) => lt.recall(agent_id, query, k),
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_evicts_oldest() {
        let m = MemoryStore::with_capacity(2, None);
        m.push(MemoryEntry {
            role: "u".into(),
            content: "1".into(),
            ts: Instant::now(),
            tags: Default::default(),
        });
        m.push(MemoryEntry {
            role: "u".into(),
            content: "2".into(),
            ts: Instant::now(),
            tags: Default::default(),
        });
        m.push(MemoryEntry {
            role: "u".into(),
            content: "3".into(),
            ts: Instant::now(),
            tags: Default::default(),
        });
        let r = m.recent(10);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].content, "2");
        assert_eq!(r[1].content, "3");
    }

    #[test]
    fn noop_long_term_is_no_op() {
        let s = NoopLongTermStore;
        s.append(
            "a",
            &MemoryEntry {
                role: "u".into(),
                content: "x".into(),
                ts: Instant::now(),
                tags: Default::default(),
            },
        )
        .unwrap();
        assert!(s.recall("a", "x", 5).unwrap().is_empty());
    }

    #[test]
    fn persist_with_no_long_term_is_ok() {
        let m = MemoryStore::default();
        m.persist(
            "a",
            &MemoryEntry {
                role: "u".into(),
                content: "x".into(),
                ts: Instant::now(),
                tags: Default::default(),
            },
        )
        .unwrap();
    }
}
