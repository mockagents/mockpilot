use std::path::Path;

/// `rust_embed` requires its target folder to exist at compile time. The React
/// UI (`ui/dist/`) is a generated artifact that is not committed and may not be
/// built yet (`cd ui && npm run build`). Without this, building with the
/// `embed-ui` feature fails hard with "folder does not exist", which cascades to
/// every crate that depends on `mockpilot-admin`.
///
/// When the feature is enabled we ensure the directory exists (creating an empty
/// one if needed) so compilation always succeeds; if the real UI hasn't been
/// built, the server simply serves a "UI not available" placeholder at runtime.
fn main() {
    if std::env::var_os("CARGO_FEATURE_EMBED_UI").is_some() {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");
        let dist = Path::new(&manifest_dir).join("../../ui/dist");
        if !dist.exists() {
            let _ = std::fs::create_dir_all(&dist);
        }
        println!("cargo:rerun-if-changed=../../ui/dist");
    }
}
