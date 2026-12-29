//! The application manifest (without it Windows loads the old common controls, and the program
//! doesn't start), the icon, and the version information Explorer shows. On every system, the
//! translations in po/, compiled into locale/, where patois looks for them.

use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, Setting, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/monsun.ico");
    compile_translations();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = new_manifest("Monsun.Desktop")
        .supported_os(SupportedOS::Windows10..=SupportedOS::Windows10)
        .active_code_page(ActiveCodePage::Utf8)
        .dpi_awareness(DpiAwareness::PerMonitorV2)
        .long_path_aware(Setting::Enabled);
    embed_manifest(manifest).expect("embedding the Windows manifest");
    // The icon gets resource ID 1, which the window loads too.
    winresource::WindowsResource::new()
        .set_icon_with_id("assets/monsun.ico", "1")
        .set("ProductName", "Monsun")
        .set("FileDescription", "Monsun: Music Assistant player")
        .set("CompanyName", "Rui Batista")
        .set("LegalCopyright", "Rui Batista")
        .set("OriginalFilename", "monsun.exe")
        .compile()
        .expect("embedding the icon and version information");
}

/// In Rust, so that building needs no gettext tools.
fn compile_translations() {
    // Editors' comments vary, and the parser doesn't take them all.
    let mut options = polib::po_file::POParseOptions::new();
    options.message_body_only = true;
    for language in ["pt_PT", "pt_BR"] {
        let source = format!("po/{language}.po");
        let folder = format!("locale/{}/LC_MESSAGES", language.to_lowercase());
        let compiled = format!("{folder}/monsun.mo");
        println!("cargo:rerun-if-changed={source}");
        println!("cargo:rerun-if-changed={compiled}");
        let catalog = polib::po_file::parse_with_option(source.as_ref(), &options)
            .unwrap_or_else(|e| panic!("reading {source}: {e}"));
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("making {folder}: {e}"));
        polib::mo_file::write(&catalog, compiled.as_ref())
            .unwrap_or_else(|e| panic!("writing {compiled}: {e}"));
    }
}
