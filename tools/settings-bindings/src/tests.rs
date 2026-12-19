use super::*;
use syn::parse_quote;

#[test]
fn finds_explicit_clap_id_across_attributes() {
    let field: Field = parse_quote! {
        #[arg(long, value_name = "SIZE")]
        #[arg(id = id::FONT_SIZE, overrides_with = id::FONT_SIZE)]
        font_size: f32
    };

    let id = clap_id(&field).unwrap();
    assert_eq!(quote!(#id).to_string(), quote!(id::FONT_SIZE).to_string());
}

#[test]
fn reports_missing_id_for_bound_field() {
    let input = parse_quote! {
        #[settings(type = Settings)]
        struct Opt {
            #[arg(long)]
            #[settings(bind = font.size)]
            font_size: f32,
        }
    };

    let error = expand(input).unwrap_err();
    assert_eq!(
        error.to_string(),
        "a settings binding requires an explicit #[arg(id = ...)]"
    );
}

#[test]
fn generates_defaults_and_only_patches_two_way_bindings() {
    let code = expand(parse_quote! {
        #[settings(type = config::Settings)]
        struct Opt {
            plain: bool,
            #[arg(id = "font-size")]
            #[settings(bind = font.size)]
            font_size: f32,
            #[arg(id = "height")]
            #[settings(default = settings.terminal.height)]
            height: u16,
            #[arg(id = "theme")]
            #[settings(optional = settings.syntax.theme.as_ref())]
            theme: Option<String>,
        }
    })
    .unwrap()
    .to_string();

    assert!(code.contains("settings : & config :: Settings"));
    assert!(code.contains("settings . terminal . height"));
    assert!(code.contains("settings . syntax . theme . as_ref"));
    assert!(!code.contains("self . height"));
    assert!(!code.contains("self . theme"));
    assert!(!code.contains("plain"));
}

#[test]
fn rejects_unsupported_structs_and_annotations() {
    for (input, expected) in [
        (
            parse_quote!(
                struct Opt {}
            ),
            "expected #[settings(type = Type)]",
        ),
        (
            parse_quote!(
                #[settings(type = Settings)]
                enum Opt {}
            ),
            "SettingsBindings requires a struct",
        ),
        (
            parse_quote!(
                #[settings(type = Settings)]
                struct Opt(bool);
            ),
            "SettingsBindings requires named fields",
        ),
        (
            parse_quote! {
                #[settings(type = Settings)]
                struct Opt {
                    #[arg(id = "invalid")]
                    #[settings(wrong = field)]
                    field: bool,
                }
            },
            "expected bind, default, or optional",
        ),
    ] {
        assert_eq!(expand(input).unwrap_err().to_string(), expected);
    }
}
