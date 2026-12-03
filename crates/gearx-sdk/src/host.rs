//! Host imports for modules compiled to wasm32. On the host side
//! (e.g. running in a unit test) a stub backend is used that prints
//! to stderr and stores kv pairs in a thread-local.

#[cfg(target_arch = "wasm32")]
mod imp {
    #[link(wasm_import_module = "gearx")]
    extern "C" {
        fn __gearx_log(level: u32, ptr: *const u8, len: usize);
    }

    pub mod log {
        pub fn trace(msg: &str) {
            unsafe { super::__gearx_log(0, msg.as_ptr(), msg.len()) }
        }
        pub fn info(msg: &str) {
            unsafe { super::__gearx_log(1, msg.as_ptr(), msg.len()) }
        }
        pub fn warn(msg: &str) {
            unsafe { super::__gearx_log(2, msg.as_ptr(), msg.len()) }
        }
        pub fn error(msg: &str) {
            unsafe { super::__gearx_log(3, msg.as_ptr(), msg.len()) }
        }
    }

    pub mod kv {
        extern "C" {
            fn __gearx_kv_get(key_ptr: *const u8, key_len: usize) -> u64;
            fn __gearx_kv_set(
                key_ptr: *const u8,
                key_len: usize,
                val_ptr: *const u8,
                val_len: usize,
            ) -> i32;
        }
        pub fn get(key: &str) -> Option<String> {
            let packed = unsafe { __gearx_kv_get(key.as_ptr(), key.len()) };
            let len = (packed & 0xFFFF_FFFF) as usize;
            let ptr = (packed >> 32) as *const u8;
            if len == 0 || ptr.is_null() {
                return None;
            }
            unsafe { std::slice::from_raw_parts(ptr, len) }
                .iter()
                .copied()
                .map(|b| b as char)
                .collect::<String>()
                .into()
        }
        pub fn set(key: &str, val: &str) -> Result<(), String> {
            let r = unsafe { __gearx_kv_set(key.as_ptr(), key.len(), val.as_ptr(), val.len()) };
            if r == 0 {
                Ok(())
            } else {
                Err(format!("kv set failed: {r}"))
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    pub mod log {
        pub fn trace(msg: &str) {
            eprintln!("[trace] {msg}");
        }
        pub fn info(msg: &str) {
            eprintln!("[info ] {msg}");
        }
        pub fn warn(msg: &str) {
            eprintln!("[warn ] {msg}");
        }
        pub fn error(msg: &str) {
            eprintln!("[error] {msg}");
        }
    }

    pub mod kv {
        use std::cell::RefCell;
        use std::collections::HashMap;
        thread_local! { static STORE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new()); }
        pub fn get(key: &str) -> Option<String> {
            STORE.with(|s| s.borrow().get(key).cloned())
        }
        pub fn set(key: &str, val: &str) -> Result<(), String> {
            STORE.with(|s| s.borrow_mut().insert(key.into(), val.into()));
            Ok(())
        }
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn log_info_no_panic() {
        log::info("hello");
    }
    #[test]
    fn kv_roundtrip() {
        kv::set("k", "v").unwrap();
        assert_eq!(kv::get("k").as_deref(), Some("v"));
    }
}
