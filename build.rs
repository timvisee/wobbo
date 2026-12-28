// The web UI is embedded from web/dist. Make sure the directory exists so the
// server also compiles before the UI has been built.
fn main() {
    std::fs::create_dir_all("web/dist").expect("create web/dist");
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=web/dist");
}
