//! Connect settings to Clap defaults and apply parsed values back to settings.
//!
//! The struct declares the settings type with `#[settings(type = Type)]`. A bound
//! field must have an explicit Clap argument ID and one of these annotations:
//!
//! - `#[settings(bind = section.field)]` uses the settings field as a default and
//!   writes the parsed value back, using `From` conversions in both directions.
//! - `#[settings(default = expression)]` evaluates with `settings: &Type` in scope.
//! - `#[settings(optional = expression)]` does the same for an optional default.

#[cfg(not(test))]
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Expr, Field, Fields, Meta, MetaNameValue, Result, Token, Type,
    punctuated::Punctuated,
};

// The compiler invokes this entry point. Unit tests exercise the token-based expansion.
#[cfg(not(test))]
#[proc_macro_derive(SettingsBindings, attributes(settings))]
pub fn derive_settings_bindings(input: TokenStream) -> TokenStream {
    expand(syn::parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> Result<Tokens> {
    let name = &input.ident;
    let settings_type = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("settings"))
        .ok_or_else(|| Error::new_spanned(name, "expected #[settings(type = Type)]"))?;
    let settings_type = settings_type.parse_args_with(|input: syn::parse::ParseStream<'_>| {
        input.parse::<Token![type]>()?;
        input.parse::<Token![=]>()?;
        input.parse::<Type>()
    })?;
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(
            name,
            "SettingsBindings requires a struct",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new_spanned(
            name,
            "SettingsBindings requires named fields",
        ));
    };

    let mut defaults = Vec::new();
    let mut patches = Vec::new();
    for field in &fields.named {
        let Some(attribute) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("settings"))
        else {
            continue;
        };

        let MetaNameValue { path, value, .. } = attribute.parse_args()?;
        let id = clap_id(field)?;
        let ty = &field.ty;
        let field = &field.ident;

        let apply = if path.is_ident("bind") {
            patches.push(quote! { settings.#value = Self::convert_setting(&self.#field); });
            quote! { arg.required(false).default_value(Self::convert_setting::<_, #ty>(&settings.#value).to_string()) }
        } else if path.is_ident("default") {
            quote! { arg.required(false).default_value((#value).to_string()) }
        } else if path.is_ident("optional") {
            quote! { arg.default_values((#value).map(|value| value.to_string())) }
        } else {
            return Err(Error::new_spanned(
                path,
                "expected bind, default, or optional",
            ));
        };

        defaults.push(quote! { id if id == #id => #apply, });
    }

    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #name #type_generics #where_clause {
            fn apply_defaults(command: ::clap::Command, settings: &#settings_type) -> ::clap::Command {
                command.mut_args(|arg| match arg.get_id().as_str() {
                    #(#defaults)*
                    _ => arg,
                })
            }

            fn patch_bound_settings(&self, settings: &mut #settings_type) {
                #(#patches)*
            }

            fn convert_setting<T: Clone, U: From<T>>(value: &T) -> U {
                U::from(value.clone())
            }
        }
    })
}

fn clap_id(field: &Field) -> Result<Expr> {
    for attr in field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("arg"))
    {
        for meta in attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
            if let Meta::NameValue(pair) = meta
                && pair.path.is_ident("id")
            {
                return Ok(pair.value);
            }
        }
    }
    Err(Error::new_spanned(
        field,
        "a settings binding requires an explicit #[arg(id = ...)]",
    ))
}

#[cfg(test)]
mod tests;
