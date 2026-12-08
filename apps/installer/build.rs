fn main() {
    println!(
        "cargo:rerun-if-changed=../../target/release/Kumo app.exe"
    );
    tauri_build::build()
}
