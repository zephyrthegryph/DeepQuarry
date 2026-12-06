use proc_macro2::{Ident, TokenStream};
use quote::quote;
use syn::spanned::Spanned;

mod component;
mod events;
mod query;

/// `#[component(domain = gas, kind = 1, dm = "/obj/...")]` on a struct
/// (`doc/rewrite/rust_bindings.md` §2). Re-exported as `vg::component` from
/// `vg_core::vg`. Field roles are declared with `#[vg(config|state|input, ...)]`;
/// see the doc for the full grammar.
#[proc_macro_attribute]
pub fn component(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    component::expand(attr, item)
}

/// `#[query(Type, name = [fields...], ...)]` (§3): one query method per
/// named group. Re-exported as `vg::query`.
#[proc_macro_attribute]
pub fn query(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let extra = query::expand(attr);
    let mut out = item;
    out.extend(extra);
    out
}

/// `#[events(Type)] pub enum FooEvent { ... }` (§3, §8): numeric ids and
/// `snake_case` names for the generated DM dispatcher. Re-exported as
/// `vg::events`.
#[proc_macro_attribute]
pub fn events(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    events::expand(attr, item)
}

/// The one verdigris bind macro. Every function DM can call is declared with it:
/// ```ignore
/// /// Doc comment, copied into the generated DM binding.
/// #[auxmacros::bind("/datum/gas_mixture/proc/total_moles")]
/// fn total_moles_hook(src: ByondValue) -> Result<ByondValue> { ... }
/// ```
/// It expands to `#[byondapi::bind(...)]` (exported symbol `<fn>_ffi`) around a body
/// that
/// - catches panics, so a bad DM argument becomes a DM runtime through
///   `/proc/byondapi_stack_trace` instead of unwinding across `extern "C"` and
///   aborting DreamDaemon;
/// - wraps every error with the bind's name, so the runtime says which bind failed.
///
/// The proc path argument is documentation only. DM never calls it: the generator
/// (`tools/build/lib/verdigris_bindings.ts`) scans for this attribute and writes
/// `/proc/vg_<fn>(args)` into `code/__defines/verdigris/_bindings.dm`, with a cached
/// `load_ext` handle. The function MUST return `eyre::Result<ByondValue>`.
#[proc_macro_attribute]
pub fn bind(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    wrap_bind(attr, item, quote!(::byondapi::bind), false)
}

/// As [`bind`], for variadic binds: the body sees the DM arguments as `args`.
/// The generated DM proc is `/proc/vg_<fn>(...)`.
#[proc_macro_attribute]
pub fn bind_raw_args(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    wrap_bind(attr, item, quote!(::byondapi::bind_raw_args), true)
}

/// The shared expansion. Under BYOND (the default) it is `#[byondapi::bind]` around the guarded body. With the
/// `inproc` feature (the own runtime, no byondapi) the same guarded body stays a plain function and a
/// `vg_host::NativeBind` row is submitted for it: the symbol DM names (`<fn>_ffi`), the proc path, the argument
/// counts and a caller that unpacks the argument slice the way byondapi's generated export does (a missing argument is null).
fn wrap_bind(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
    inner: TokenStream,
    raw_args: bool,
) -> proc_macro::TokenStream {
    let attr = TokenStream::from(attr);
    let mut input = syn::parse_macro_input!(item as syn::ItemFn);
    let name = input.sig.ident.to_string();
    let context = format!("in verdigris bind `{}`", input.sig.ident);
    if cfg!(feature = "inproc") {
        return wrap_bind_inproc(attr, &mut input, &name, &context, raw_args);
    }
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    quote! {
        #[#inner(#attr)]
        #(#attrs)*
        #vis #sig {
            static __VG_BIND_STATS: ::auxcallback::panic_guard::BindStats =
                ::auxcallback::panic_guard::BindStats::new(#name);
            ::auxcallback::panic_guard::run_counted(&__VG_BIND_STATS, #context, move || #block)
        }
    }
    .into()
}

fn wrap_bind_inproc(
    attr: TokenStream,
    input: &mut syn::ItemFn,
    name: &str,
    context: &str,
    raw_args: bool,
) -> proc_macro::TokenStream {
    let ident = input.sig.ident.clone();
    let symbol = format!("{name}_ffi");
    let proc_path = if attr.is_empty() {
        let path = format!("/proc/{name}");
        quote!(#path)
    } else {
        attr
    };
    let (min_args, max_args, call) = if raw_args {
        let arg: syn::FnArg = syn::parse_quote!(args: &mut [::vg_host::HostValue]);
        input.sig.inputs.push(arg);
        (quote!(0usize), quote!(usize::MAX), quote!(#ident(args)))
    } else {
        let count = input.sig.inputs.len();
        let unpack = (0..count).map(|i| quote!(args.get(#i).copied().unwrap_or_default()));
        (quote!(#count), quote!(#count), quote!(#ident(#(#unpack),*)))
    };
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    quote! {
        ::vg_host::inventory::submit! {
            ::vg_host::NativeBind {
                symbol: #symbol,
                proc_path: #proc_path,
                min_args: #min_args,
                max_args: #max_args,
                call: |args: &mut [::vg_host::HostValue]| #call,
            }
        }
        #(#attrs)*
        #vis #sig {
            static __VG_BIND_STATS: ::auxcallback::panic_guard::BindStats =
                ::auxcallback::panic_guard::BindStats::new(#name);
            ::auxcallback::panic_guard::run_counted(&__VG_BIND_STATS, #context, move || #block)
        }
    }
    .into()
}

fn strip_mut_and_filter(arg: &syn::FnArg) -> Option<syn::FnArg> {
    let syn::FnArg::Typed(pattype) = arg else {
        return None;
    };
    let mut ident_clone = pattype.clone();

    match &mut *ident_clone.pat {
        syn::Pat::Ident(p) => {
            p.mutability = None;
            Some(syn::FnArg::Typed(ident_clone))
        }
        syn::Pat::Tuple(tuple) => {
            tuple.elems.iter_mut().for_each(|item| {
                let syn::Pat::Ident(item) = item else { return };
                item.mutability = None;
            });
            Some(syn::FnArg::Typed(ident_clone))
        }
        _ => Some(syn::FnArg::Typed(ident_clone)),
    }
}

/// This macros generates simd versions of functions as well as regular ones,
/// allowing these functions to run in cpus without the required instructions.
/// The specific simd feature used here is avx2.
/// Example usage:
/// ```ignore
/// // Illustrative only: `byondapi`/`auxcallback`/`ByondValue` come from the FFI
/// // crate's runtime context, which isn't available to a standalone doctest.
///#[auxmacros::generate_simd_functions]
///#[byondapi::bind("/proc/process_atmos_callbacks")]
///fn atmos_callback_handle(remaining: ByondValue) -> Result<ByondValue> {
///    auxcallback::callback_processing_hook(remaining)
///}
/// ```
#[proc_macro_attribute]
pub fn generate_simd_functions(
    _: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(item as syn::ItemFn);

    let attrs = input
        .attrs
        .into_iter()
        .map(|attr| quote! { #attr })
        .collect::<TokenStream>();

    let func_name = &input.sig.ident;
    let func_name_disp = quote!(#func_name).to_string();
    let func_name_simd = format!("{func_name_disp}_simd");
    let func_ident_simd = Ident::new(&func_name_simd, func_name.span());
    let func_name_fallback = format!("{func_name_disp}_fallback");
    let func_ident_fallback = Ident::new(&func_name_fallback, func_name.span());

    let args = &input.sig.inputs;
    let body = input.block;
    let func_return = input.sig.output;

    if let Some(recv) = args
        .iter()
        .find(|item| matches!(item, syn::FnArg::Receiver(_)))
    {
        return syn::Error::new(recv.span(), "Self is not supported!")
            .to_compile_error()
            .into();
    }

    let args_nonmut = args
        .iter()
        .filter_map(strip_mut_and_filter)
        .map(|item| quote! {#item})
        .collect::<syn::punctuated::Punctuated<TokenStream, syn::Token![,]>>();

    let args_typeless = args
        .iter()
        .filter_map(strip_mut_and_filter)
        .filter_map(|arg| {
            let syn::FnArg::Typed(pattype) = arg else {
                return None;
            };
            let pattype = &*pattype.pat;
            Some(quote! {#pattype})
        })
        .collect::<syn::punctuated::Punctuated<TokenStream, syn::Token![,]>>();

    quote! {
        #attrs
        fn #func_name(#args_nonmut) #func_return {
            // This `unsafe` block is safe because we're testing
            // that the `avx2` feature is indeed available on our CPU.
            if *crate::_SIMD_DETECTED.get_or_init(|| is_x86_feature_detected!("avx2")) {
                unsafe { #func_ident_simd(#args_typeless) }
            } else {
                #func_ident_fallback(#args_typeless)
            }
        }

        #[target_feature(enable = "avx2")]
        unsafe fn #func_ident_simd(#args_nonmut) #func_return {
            #func_ident_fallback(#args_typeless)
        }

        #[inline(always)]
        fn #func_ident_fallback(#args) #func_return
        #body
    }
    .into()
}
