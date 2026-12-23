//! Writes the face girens-bridge shows to JavaScript.
//!
//! UniFFI writes the bindings for Swift, Kotlin and C# from the methods of
//! `Bridge`; it has none for a browser. [`web`] goes on a block of those
//! methods instead and writes, for each, one that wasm-bindgen exports:
//! arguments and what comes back cross as plain JavaScript values, and the
//! TypeScript that is generated along names their types.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::{
    FnArg, GenericArgument, ImplItem, ItemImpl, Pat, PathArguments, ReturnType, Type, Visibility,
};

/// `some_name` as JavaScript writes it: `someName`.
fn camel(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for letter in name.chars() {
        if letter == '_' {
            upper = true;
        } else if upper {
            out.extend(letter.to_uppercase());
            upper = false;
        } else {
            out.push(letter);
        }
    }
    out
}

/// The one type between the `<>` of the last part of a path.
fn inner(path: &syn::Path) -> Option<&Type> {
    match &path.segments.last()?.arguments {
        PathArguments::AngleBracketed(arguments) => arguments.args.iter().find_map(|argument| {
            match argument {
                GenericArgument::Type(inner) => Some(inner),
                _ => None,
            }
        }),
        _ => None,
    }
}

/// All types between the `<>` of the last part of a path.
fn inners(path: &syn::Path) -> Vec<&Type> {
    match path.segments.last().map(|segment| &segment.arguments) {
        Some(PathArguments::AngleBracketed(arguments)) => arguments
            .args
            .iter()
            .filter_map(|argument| match argument {
                GenericArgument::Type(inner) => Some(inner),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The TypeScript name of a Rust type as it crosses.
fn typescript(ty: &Type) -> String {
    match ty {
        Type::Reference(reference) => typescript(&reference.elem),
        Type::Tuple(tuple) if tuple.elems.is_empty() => "void".into(),
        Type::Tuple(tuple) => {
            let parts: Vec<String> = tuple.elems.iter().map(typescript).collect();
            format!("[{}]", parts.join(", "))
        }
        Type::Path(path) => {
            let Some(last) = path.path.segments.last() else {
                return "unknown".into();
            };
            let name = last.ident.to_string();
            match name.as_str() {
                "String" | "str" => "string".into(),
                "bool" => "boolean".into(),
                "u8" | "u16" | "u32" | "u64" | "usize" | "i8" | "i16" | "i32" | "i64" | "isize"
                | "f32" | "f64" => "number".into(),
                "Vec" => match inner(&path.path) {
                    Some(inner) => {
                        let inner = typescript(inner);
                        if inner.contains(' ') {
                            format!("({inner})[]")
                        } else {
                            format!("{inner}[]")
                        }
                    }
                    None => "unknown[]".into(),
                },
                "Option" => match inner(&path.path) {
                    Some(inner) => format!("{} | undefined", typescript(inner)),
                    None => "unknown".into(),
                },
                "HashMap" | "BTreeMap" => match inners(&path.path).as_slice() {
                    [key, value] => format!("Record<{}, {}>", typescript(key), typescript(value)),
                    _ => "Record<string, unknown>".into(),
                },
                "Arc" | "Box" | "Rc" => inner(&path.path).map_or("unknown".into(), typescript),
                _ => name,
            }
        }
        _ => "unknown".into(),
    }
}

/// Whether a type is `Vec<u8>`.
fn is_bytes(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    let vec = path.path.segments.last().is_some_and(|last| last.ident == "Vec");
    vec && matches!(inner(&path.path), Some(Type::Path(of)) if of.path.is_ident("u8"))
}

/// What a method gives when all goes well, and whether it can fail.
fn outcome(output: &ReturnType) -> (Option<&Type>, bool) {
    let ReturnType::Type(_, ty) = output else {
        return (None, false);
    };
    if let Type::Path(path) = &**ty {
        if path.path.segments.last().is_some_and(|last| last.ident == "Result") {
            return (inner(&path.path), true);
        }
    }
    (Some(ty), false)
}

/// On a block of methods of `Bridge`: also exports each public method that
/// takes `&self` to JavaScript, as a method of the `Bridge` there, by its
/// name in camel case. What is `async` gives a promise.
#[proc_macro_attribute]
pub fn web(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut block = syn::parse_macro_input!(item as ItemImpl);
    let mut exported = Vec::new();

    for item in &mut block.items {
        let ImplItem::Fn(method) = item else { continue };
        // What UniFFI is told about a method means nothing here.
        let constructor = method
            .attrs
            .iter()
            .any(|attribute| attribute.path().segments.iter().any(|part| part.ident == "uniffi"));
        method
            .attrs
            .retain(|attribute| !attribute.path().segments.iter().any(|part| part.ident == "uniffi"));
        let takes_self = matches!(method.sig.inputs.first(), Some(FnArg::Receiver(_)));
        if constructor || !takes_self || !matches!(method.vis, Visibility::Public(_)) {
            continue;
        }

        let name = &method.sig.ident;
        let js_name = camel(&name.to_string());
        // What says where a method exists says the same of its twin.
        let docs: Vec<_> = method
            .attrs
            .iter()
            .filter(|attribute| {
                attribute.path().is_ident("doc") || attribute.path().is_ident("cfg")
            })
            .collect();
        let mut parameters = Vec::new();
        let mut reads = Vec::new();
        let mut names = Vec::new();
        for (index, input) in method.sig.inputs.iter().enumerate().skip(1) {
            let FnArg::Typed(input) = input else { continue };
            let ident = match &*input.pat {
                Pat::Ident(pattern) => pattern.ident.clone(),
                _ => format_ident!("argument{index}"),
            };
            let ty = &input.ty;
            let label = camel(&ident.to_string());
            // Bytes come as they are in the browser, not number by number.
            if is_bytes(ty) {
                parameters.push(quote! {
                    #[wasm_bindgen(js_name = #label)]
                    #ident: ::js_sys::Uint8Array
                });
                reads.push(quote! {
                    let #ident: #ty = #ident.to_vec();
                });
                names.push(ident);
                continue;
            }
            let ts = typescript(ty);
            parameters.push(quote! {
                #[wasm_bindgen(unchecked_param_type = #ts, js_name = #label)]
                #ident: ::wasm_bindgen::JsValue
            });
            reads.push(quote! {
                let #ident: #ty = crate::web::from_js(#ident, #label)?;
            });
            names.push(ident);
        }
        let (gives, fails) = outcome(&method.sig.output);
        let ts = gives.map_or("void".into(), typescript);
        let call = if method.sig.asyncness.is_some() {
            quote! { bridge.#name(#(#names),*).await }
        } else {
            quote! { bridge.#name(#(#names),*) }
        };
        let call = if fails {
            quote! { #call.map_err(crate::web::error_to_js)? }
        } else {
            call
        };
        let body = quote! {
            #(#reads)*
            let gives = #call;
            crate::web::to_js(&gives)
        };
        let web_name = syn::Ident::new(&format!("{name}"), Span::call_site());
        if method.sig.asyncness.is_some() {
            let promise = format!("Promise<{ts}>");
            exported.push(quote! {
                #(#docs)*
                #[wasm_bindgen(js_name = #js_name, unchecked_return_type = #promise)]
                pub fn #web_name(&self, #(#parameters),*) -> ::js_sys::Promise {
                    let bridge = self.0.clone();
                    ::wasm_bindgen_futures::future_to_promise(async move { #body })
                }
            });
        } else if ts == "void" {
            // Nothing comes back, and `void` is no type to name.
            exported.push(quote! {
                #(#docs)*
                #[wasm_bindgen(js_name = #js_name)]
                pub fn #web_name(
                    &self,
                    #(#parameters),*
                ) -> ::core::result::Result<(), ::wasm_bindgen::JsValue> {
                    let bridge = &self.0;
                    #(#reads)*
                    #call;
                    Ok(())
                }
            });
        } else {
            exported.push(quote! {
                #(#docs)*
                #[wasm_bindgen(js_name = #js_name, unchecked_return_type = #ts)]
                pub fn #web_name(
                    &self,
                    #(#parameters),*
                ) -> ::core::result::Result<::wasm_bindgen::JsValue, ::wasm_bindgen::JsValue> {
                    let bridge = &self.0;
                    #body
                }
            });
        }
    }

    let web: Tokens = if exported.is_empty() {
        Tokens::new()
    } else {
        quote! {
            const _: () = {
                use ::wasm_bindgen::prelude::wasm_bindgen;

                use crate::web::WebBridge;

                #[wasm_bindgen(js_class = "Bridge")]
                impl WebBridge {
                    #(#exported)*
                }
            };
        }
    };
    quote! {
        #block
        #web
    }
    .into()
}

/// On a record or an enum the bridge hands over: lets it cross to
/// JavaScript as a plain value with its names in camel case, and has its
/// TypeScript written. An enum without fields is the name of the variant,
/// one with fields an object that says which in `type`.
#[proc_macro_attribute]
pub fn web_type(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(item as syn::Item);
    let serde = match &item {
        syn::Item::Enum(item)
            if item
                .variants
                .iter()
                .any(|variant| !matches!(variant.fields, syn::Fields::Unit)) =>
        {
            quote! {
                #[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
            }
        }
        _ => quote! { #[serde(rename_all = "camelCase")] },
    };
    quote! {
        #[derive(::serde::Serialize, ::serde::Deserialize, ::tsify::Tsify)]
        #serde
        #[tsify(hashmap_as_object)]
        #item
    }
    .into()
}
