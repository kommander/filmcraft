//! Lets a build stamp its own identity into `--version`.
//!
//! `FILMCRAFT_BUILD_SUFFIX` at compile time becomes the `+suffix` of the version the CLI prints,
//! so a build from a fork says which build it is (`0.21.1+kommander.<sha>`). Unset, the version is
//! the crate's own and nothing changes.

fn main() {
    println!("cargo:rerun-if-env-changed=FILMCRAFT_BUILD_SUFFIX");
}
