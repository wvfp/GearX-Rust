//! `#[tool]` — export a Rust function as a gearx WASM tool.
//!
//! ```ignore
//! use gearx_sdk_macros::tool;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Deserialize)]
//! struct Args { text: String }
//!
//! #[derive(Serialize)]
//! struct Out { echoed: String }
//!
//! #[tool]
//! fn echo(args: Args) -> Out { Out { echoed: args.text } }
//! ```

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

#[proc_macro_attribute]
pub fn tool(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemFn);
    let fn_name = &input.sig.ident;
    let export_name = format!("gearx_tool_{}", fn_name);
    let block = &input.block;
    let args_ty = match &input.sig.inputs.first() {
        Some(syn::FnArg::Typed(pat_ty)) => &pat_ty.ty,
        _ => {
            return syn::Error::new_spanned(
                &input.sig,
                "#[tool] function must take exactly one argument (args)",
            )
            .to_compile_error()
            .into();
        }
    };
    let out_ty = match &input.sig.output {
        syn::ReturnType::Type(_, ty) => ty,
        _ => {
            return syn::Error::new_spanned(
                &input.sig,
                "#[tool] function must return a serializable value",
            )
            .to_compile_error()
            .into();
        }
    };

    let wrapper_name = quote::format_ident!("__gearx_tool_wrapper_{}", fn_name);
    let gen = quote! {
        // Original function body kept intact so IDEs can navigate to it.
        fn #fn_name(args: #args_ty) -> #out_ty #block

        // C-ABI wrapper. The export name carries the `gearx_tool_` prefix
        // so the host can discover it via the wasm exports list.
        #[export_name = #export_name]
        #[doc(hidden)]
        pub extern "C" fn #wrapper_name(args_ptr: *mut u8, args_len: usize) -> u64 {
            // `args_ptr == 0` is a *valid* wasm32 linear-memory address
            // (the first byte), so we do NOT gate on `is_null()`. We only
            // reject empty inputs, which the deserializer would reject
            // anyway and which callers should never produce in practice.
            if args_len == 0 { return 0; }
            let args_bytes: &[u8] = unsafe { std::slice::from_raw_parts(args_ptr, args_len) };
            let args: #args_ty = match serde_json::from_slice(args_bytes) {
                Ok(a) => a,
                Err(_) => return 0,
            };
            let out: #out_ty = #fn_name(args);
            let bytes = match serde_json::to_vec(&out) {
                Ok(b) => b,
                Err(_) => return 0,
            };
            // Pack (ptr << 32) | len for the host to read. The vector is
            // leaked; the host copies the bytes out before calling
            // back into a free function (v0.1: caller's responsibility to
            // copy immediately).
            let len = bytes.len() as u64;
            let ptr = bytes.as_ptr() as u64;
            std::mem::forget(bytes);
            (ptr << 32) | len
        }
    };
    gen.into()
}
