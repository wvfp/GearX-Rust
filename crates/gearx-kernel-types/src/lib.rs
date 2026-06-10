//! Pure-data schema types shared by the gearx engine and the
//! gearx author SDK. No runtime deps beyond serialization.

pub mod module_id;
pub mod semver;
pub mod permission;
pub mod wasm_manifest;

pub use module_id::{ModuleId, ModuleIdError};
pub use semver::{SemVer, SemVerReq, SemVerReqError};
pub use permission::Permission;
pub use wasm_manifest::{Dep, ToolSpec, WasmModuleManifest, WasmLoadError, MANIFEST_SECTION_NAME};
