//! The application manifest (without it Windows loads the old common controls, and the program
//! doesn't start), the icon, and the version information Explorer shows. The translations are
//! compiled by monsun-core's.

use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, Setting, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/monsun.ico");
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
