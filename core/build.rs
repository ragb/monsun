//! The translations in the repository's po/, compiled into locale/ here, where patois looks for
//! them. In Rust, so that building needs no gettext tools.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Editors' comments vary, and the parser doesn't take them all.
    let mut options = polib::po_file::POParseOptions::new();
    options.message_body_only = true;
    // patois names the catalog after the crate that embeds it.
    let domain = std::env::var("CARGO_PKG_NAME").expect("cargo sets CARGO_PKG_NAME");
    for language in ["pt_PT", "pt_BR"] {
        let source = format!("../po/{language}.po");
        let folder = format!("locale/{}/LC_MESSAGES", language.to_lowercase());
        let compiled = format!("{folder}/{domain}.mo");
        println!("cargo:rerun-if-changed={source}");
        println!("cargo:rerun-if-changed={compiled}");
        let catalog = polib::po_file::parse_with_option(source.as_ref(), &options)
            .unwrap_or_else(|e| panic!("reading {source}: {e}"));
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("making {folder}: {e}"));
        polib::mo_file::write(&catalog, compiled.as_ref())
            .unwrap_or_else(|e| panic!("writing {compiled}: {e}"));
    }
}
