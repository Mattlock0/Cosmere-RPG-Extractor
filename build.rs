#[path = "src/errata_site.rs"]
mod site;

fn main() {
    // A missing input makes Cargo run this check even on an otherwise fresh build.
    println!("cargo:rerun-if-changed=target/.errata-check-always");
    println!("cargo:rerun-if-changed=src/errata_site.rs");
    if let Err(reason) = site::check() {
        println!(
            "cargo:warning={} ({reason}). Using bundled errata.",
            site::URL
        );
    }
}
