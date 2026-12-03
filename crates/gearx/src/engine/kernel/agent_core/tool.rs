//! Tool trait + ToolRegistry + `register_fn` escape hatch + ToolContext.

use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

use crate::engine::kernel::agent_core::error::AgentError;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::module::{Permission, ToolSpec};

/// Context passed to every Tool invocation. Tools may read it but must not
/// retain references to its fields beyond the call. `Default` provides an
/// empty context for tests and stateless tools.
///
/// `world_addr` is an opaque handle (the address of the bevy ECS World).
/// It is stored as a `usize` so the struct itself remains `Send + Sync`
/// without `unsafe`. The runtime is responsible for casting the address
/// back to a typed `*mut World` inside an `unsafe` block when it actually
/// wants to dereference it.
#[derive(Default)]
pub struct ToolContext {
    /// Opaque address of the bevy ECS World (set by runtime Agent).
    /// In kernel-only code this is `None`.
    pub world_addr: Option<usize>,
    /// Entity ID of the calling Agent (if any).
    pub entity: Option<u32>,
    /// Permission policy to enforce (e.g. workspace root, max_tool_calls).
    /// None means "no policy" (kernel-only).
    pub policy: Option<Arc<()>>,
    /// Shared memory store for the calling agent.
    pub memory: Option<Arc<MemoryStore>>,
}

/// Object-safe trait for runtime dispatch. Concrete Tools implement
/// the typed `Tool` trait; the adapter `ErasedTool` exposes it as
/// `dyn ErasedTool`.
pub trait ErasedTool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError>;
}

pub trait Tool: Send + Sync + 'static {
    type Args: DeserializeOwned + Send;
    type Output: Serialize + Send;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke(&self, ctx: &ToolContext, args: Self::Args) -> Result<Self::Output, AgentError>;
}

pub struct ErasedAdapter<T: Tool>(pub T);

impl<T: Tool> ErasedTool for ErasedAdapter<T> {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn description(&self) -> &'static str {
        self.0.description()
    }
    fn permission(&self) -> Permission {
        self.0.permission()
    }
    fn schema(&self) -> serde_json::Value {
        self.0.schema()
    }
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError> {
        let parsed: T::Args =
            serde_json::from_value(args).map_err(|e| AgentError::Parse(format!("args: {e}")))?;
        let out = self.0.invoke(&ToolContext::default(), parsed)?;
        serde_json::to_value(out).map_err(|e| AgentError::Parse(format!("output: {e}")))
    }
}

pub struct FnTool {
    pub name: &'static str,
    pub description: &'static str,
    pub permission: Permission,
    pub schema: serde_json::Value,
    pub func: Arc<dyn Fn(serde_json::Value) -> Result<serde_json::Value, AgentError> + Send + Sync>,
}

impl ErasedTool for FnTool {
    fn name(&self) -> &'static str {
        self.name
    }
    fn description(&self) -> &'static str {
        self.description
    }
    fn permission(&self) -> Permission {
        self.permission
    }
    fn schema(&self) -> serde_json::Value {
        self.schema.clone()
    }
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError> {
        (self.func)(args)
    }
}

#[derive(Default)]
pub struct ToolRegistry {
    map: HashMap<String, Arc<dyn ErasedTool>>,
}

impl ToolRegistry {
    pub fn register<T: Tool>(&mut self, t: T) {
        let erased: Arc<dyn ErasedTool> = Arc::new(ErasedAdapter(t));
        self.map.insert(erased.name().to_string(), erased);
    }

    /// Register a pre-built `Box<dyn ErasedTool>`. Used by the WASM
    /// module loader, which constructs the adapter at module install
    /// time and hands the trait object to the registry directly.
    pub fn register_erased(&mut self, t: Box<dyn ErasedTool>) {
        let name = t.name().to_string();
        let arc: Arc<dyn ErasedTool> = Arc::from(t);
        self.map.insert(name, arc);
    }

    pub fn register_fn<F, A, O>(
        &mut self,
        name: &'static str,
        desc: &'static str,
        perm: Permission,
        schema: serde_json::Value,
        f: F,
    ) where
        F: Fn(A) -> Result<O, AgentError> + Send + Sync + 'static,
        A: DeserializeOwned,
        O: Serialize,
    {
        let func = Arc::new(
            move |args: serde_json::Value| -> Result<serde_json::Value, AgentError> {
                let parsed: A = serde_json::from_value(args)
                    .map_err(|e| AgentError::Parse(format!("args: {e}")))?;
                let out = f(parsed)?;
                serde_json::to_value(out).map_err(|e| AgentError::Parse(format!("output: {e}")))
            },
        );
        let t = FnTool {
            name,
            description: desc,
            permission: perm,
            schema,
            func,
        };
        self.map.insert(name.to_string(), Arc::new(t));
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ErasedTool>> {
        self.map.get(name).cloned()
    }

    pub fn list(&self) -> Vec<ToolSpec> {
        self.map
            .values()
            .map(|t| ToolSpec {
                name: t.name().to_string(),
                description: t.description().to_string(),
                schema: t.schema(),
            })
            .collect()
    }

    pub fn unregister(&mut self, name: &str) -> bool {
        self.map.remove(name).is_some()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Deserialize)]
    struct AddArgs {
        a: i32,
        b: i32,
    }
    #[derive(Serialize)]
    struct AddOut {
        sum: i32,
    }

    #[test]
    fn register_and_invoke_typed_tool() {
        struct Add;
        impl Tool for Add {
            type Args = AddArgs;
            type Output = AddOut;
            fn name(&self) -> &'static str {
                "add"
            }
            fn description(&self) -> &'static str {
                "sum two ints"
            }
            fn permission(&self) -> Permission {
                Permission::WorldRead
            }
            fn schema(&self) -> serde_json::Value {
                serde_json::json!({})
            }
            fn invoke(&self, _ctx: &ToolContext, args: AddArgs) -> Result<AddOut, AgentError> {
                Ok(AddOut {
                    sum: args.a + args.b,
                })
            }
        }
        let mut reg = ToolRegistry::default();
        reg.register(Add);
        let tool = reg.get("add").unwrap();
        let v = tool
            .invoke_json(serde_json::json!({"a": 2, "b": 3}))
            .unwrap();
        assert_eq!(v["sum"], 5);
    }

    #[test]
    fn register_fn_works() {
        let mut reg = ToolRegistry::default();
        reg.register_fn(
            "add_fn",
            "sum",
            Permission::WorldRead,
            serde_json::json!({}),
            |args: AddArgs| {
                Ok(AddOut {
                    sum: args.a + args.b,
                })
            },
        );
        let tool = reg.get("add_fn").unwrap();
        let v = tool
            .invoke_json(serde_json::json!({"a": 10, "b": 5}))
            .unwrap();
        assert_eq!(v["sum"], 15);
    }

    #[test]
    fn unregister() {
        let mut reg = ToolRegistry::default();
        reg.register_fn(
            "x",
            "x",
            Permission::WorldRead,
            serde_json::json!({}),
            |a: AddArgs| Ok(AddOut { sum: a.a }),
        );
        assert_eq!(reg.len(), 1);
        assert!(reg.unregister("x"));
        assert!(reg.is_empty());
    }

    #[test]
    fn tool_context_default_is_empty() {
        let ctx = ToolContext::default();
        assert!(ctx.world_addr.is_none());
        assert!(ctx.entity.is_none());
        assert!(ctx.policy.is_none());
        assert!(ctx.memory.is_none());
    }
}
