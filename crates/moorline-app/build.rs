//! Embeds the app icon into `moorline.exe` on Windows (gpui loads the window icon from resource 1).

fn main() {
    println!("cargo:rerun-if-changed=windows/moorline.rc");
    println!("cargo:rerun-if-changed=../../packaging/icons/moorline.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // A build script has no caller to hand an error to: a missing icon must stop the build.
        embed_resource::compile("windows/moorline.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource of moorline.exe");
    }
}
