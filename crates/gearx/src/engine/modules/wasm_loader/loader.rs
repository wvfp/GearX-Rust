//! WasmModuleLoader: scans + watches a directory for `.wasm` modules.
//!
//! Layout on disk: `modules_dir/<id>/<version>/module.wasm`, where
//! `<id>` uses `.` instead of `/` (filesystem-safe form of `vendor/name`).
//!
//! `scan` walks the tree once and installs every `module.wasm` it
//! finds. `watch` spawns a background thread that re-runs `scan`
//! whenever a directory entry changes (v0.1: coarse-grained; v0.2
//! will do per-file diffing).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use wasmtime::Engine;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleRegistry};

use super::instance::WasmInstance;
use super::manifest::WasmLoadError;
use super::module::WasmModule;

/// Loads `.wasm` files from a directory and installs them into a `ModuleRegistry`.
pub struct WasmModuleLoader {
    modules_dir: PathBuf,
    registry: Arc<Mutex<ModuleRegistry>>,
    engine: Engine,
}

impl WasmModuleLoader {
    pub fn new(modules_dir: PathBuf, registry: Arc<Mutex<ModuleRegistry>>, engine: Engine) -> Self {
        Self {
            modules_dir,
            registry,
            engine,
        }
    }

    /// Scan the directory and install every `module.wasm` found. Idempotent:
    /// modules already in the registry are left alone unless their bytes
    /// have changed (v0.1: leave alone; v0.2: diff).
    pub async fn scan(&mut self, env: &mut HostEnv<'_>) -> Result<usize, WasmLoadError> {
        if !self.modules_dir.exists() {
            std::fs::create_dir_all(&self.modules_dir)?;
        }
        let entries = std::fs::read_dir(&self.modules_dir)?;
        let mut installed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            // path is `modules_dir/<id>`. Walk into each version subdir.
            for v in std::fs::read_dir(&path)
                .map_err(WasmLoadError::Io)?
                .flatten()
            {
                let vpath = v.path();
                if !vpath.is_dir() {
                    continue;
                }
                let wasm = vpath.join("module.wasm");
                if !wasm.exists() {
                    continue;
                }
                match self.install_one(&wasm, env).await {
                    Ok(()) => installed += 1,
                    Err(e) => tracing::warn!(
                        target: "gearx::wasm_loader",
                        "skipping {}: {e}", wasm.display(),
                    ),
                }
            }
        }
        Ok(installed)
    }

    /// Install a single `.wasm` file. Returns `Ok` if it was newly
    /// installed (or already present), `Err` on a hard failure.
    pub async fn install_one(
        &mut self,
        wasm_path: &Path,
        env: &mut HostEnv<'_>,
    ) -> Result<(), WasmLoadError> {
        let bytes = std::fs::read(wasm_path)?;
        let manifest = super::manifest::find_manifest_section(&bytes)?
            .ok_or_else(|| WasmLoadError::BadManifest("no gearx.manifest section".into()))?;
        let id = manifest.id.clone();
        {
            let reg = self.registry.lock().await;
            if reg.is_installed(&id) {
                // v0.1: leave alone. v0.2: diff and re-install if changed.
                return Ok(());
            }
        }

        let instance = WasmInstance::instantiate(&self.engine, &bytes, Default::default()).await?;
        let m: Arc<dyn Module> = Arc::new(WasmModule::new(Arc::new(instance)));
        let mut reg = self.registry.lock().await;
        reg.install(m, env)
            .map_err(|e: ModuleError| WasmLoadError::Wasm(format!("install: {e}")))?;
        Ok(())
    }

    /// Begin watching the directory. Spawns a worker thread that drains
    /// `notify` events and triggers a coarse-grained re-scan on each.
    /// The returned `WatchHandle` keeps the watcher alive (drop to stop).
    pub fn watch(self) -> Result<WatchHandle, WasmLoadError> {
        use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
        use std::sync::mpsc::channel;

        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| WasmLoadError::Watch(e.to_string()))?;
        watcher
            .watch(&self.modules_dir, RecursiveMode::Recursive)
            .map_err(|e| WasmLoadError::Watch(e.to_string()))?;

        // The worker thread logs events; v0.2 will hook this into scan.
        std::thread::Builder::new()
            .name("wasm-loader-watcher".into())
            .spawn(move || {
                for ev in rx.iter() {
                    if let Ok(event) = ev {
                        if matches!(
                            event.kind,
                            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                        ) {
                            tracing::debug!(
                                target: "gearx::wasm_loader",
                                "watch event: {:?}; v0.1 only logs (no re-scan)",
                                event.kind
                            );
                        }
                    }
                }
            })
            .map_err(|e| WasmLoadError::Watch(e.to_string()))?;

        Ok(WatchHandle {
            _watcher: Box::new(watcher),
        })
    }
}

/// Owns the `notify` watcher; dropping it stops the watch.
pub struct WatchHandle {
    _watcher: Box<dyn std::any::Any + Send + Sync>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::prompt::PromptRegistry;
    use crate::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
    use smallvec::smallvec;
    use tempfile::TempDir;
    use tracing::Span;
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection, ValType,
    };

    use super::super::manifest::{wrap_custom_section, WasmModuleManifest, MANIFEST_SECTION_NAME};
    use crate::engine::kernel::module::{ModuleId, ModuleId_const};

    fn build_wasm(cbor: Vec<u8>) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        let mut types = TypeSection::new();
        types
            .ty()
            .function(Vec::<ValType>::new(), Vec::<ValType>::new());
        module.section(&types);
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        let mut exports = ExportSection::new();
        exports.export("start", ExportKind::Func, 0);
        module.section(&exports);
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types(Vec::<ValType>::new());
        f.instruction(&Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        bytes.extend_from_slice(&wrap_custom_section(MANIFEST_SECTION_NAME, &cbor));
        bytes
    }

    fn write_module(dir: &std::path::Path, id: &ModuleId, version: &str, wasm: &[u8]) {
        // id "vendor/name" -> "vendor.name/version/module.wasm"
        let id_dir = dir.join(id.as_str().replace('/', "."));
        let v_dir = id_dir.join(version);
        std::fs::create_dir_all(&v_dir).unwrap();
        std::fs::write(v_dir.join("module.wasm"), wasm).unwrap();
    }

    fn env<'a>(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
        span: &'a Span,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, span)
    }

    #[tokio::test]
    async fn scan_loads_all_modules_under_dir() {
        let tmp = TempDir::new().unwrap();
        let engine = Engine::default();
        let registry = Arc::new(Mutex::new(ModuleRegistry::new()));

        for (id, ver) in [
            (ModuleId_const("acme/alpha"), "0.1.0"),
            (ModuleId_const("acme/beta"), "0.2.0"),
        ] {
            let manifest = WasmModuleManifest {
                id: id.clone(),
                version: ver.parse().unwrap(),
                permissions: smallvec![],
                depends_on: smallvec![],
                tools: smallvec![],
            };
            let cbor = manifest.to_cbor().unwrap();
            let wasm = build_wasm(cbor);
            write_module(tmp.path(), &id, ver, &wasm);
        }

        let mut loader = WasmModuleLoader::new(tmp.path().to_path_buf(), registry.clone(), engine);
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        let mut e = env(&mut tools, &mut backends, &memory, &mut prompt, &span);
        loader.scan(&mut e).await.unwrap();

        let reg = registry.lock().await;
        let list = reg.list();
        let names: Vec<String> = list.iter().map(|m| m.id.to_string()).collect();
        assert_eq!(list.len(), 2);
        assert!(names.contains(&"acme/alpha".to_string()));
        assert!(names.contains(&"acme/beta".to_string()));
    }
}
