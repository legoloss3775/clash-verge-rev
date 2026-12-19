fn main() {
    // rust-i18n reads these files at macro expansion time.
    println!("cargo::rerun-if-changed=locales");
}
