//! Bundles the action icons into the binary so they work wherever it is run from.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let status = Command::new("glib-compile-resources")
        .args(["--sourcedir=resources", "--target"])
        .arg(out_dir.join("apx-gui.gresource"))
        .arg("resources/apx-gui.gresource.xml")
        .status()
        .expect("glib-compile-resources not found (install libglib2.0-dev-bin)");
    assert!(status.success(), "glib-compile-resources failed");
    println!("cargo:rerun-if-changed=resources");
}
