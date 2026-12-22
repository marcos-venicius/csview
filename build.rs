//! Compiles the icon into `csview.exe` as a Win32 resource (NFR-12).
//!
//! Cargo has no notion of resources, so without this the binary carries no
//! icon: Explorer, the taskbar and the Start Menu entry would all show the
//! generic one.

fn main() {
    // A resource section means nothing to ELF: building for anything but
    // Windows, there is nothing to do. `winresource` is declared only under
    // `cfg(windows)`, and for a build dependency that is matched against the
    // machine that builds, not the target: a cross-build from Linux would
    // skip it and make an .exe with no icon. The Windows build runs on a
    // Windows runner, whose checks read the icon back out of the .exe.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rerun-if-changed=assets/csview.ico");

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/csview.ico");
        // The name, description and version come from Cargo.toml; these two
        // have nowhere else to come from. The file's Properties dialog shows
        // them.
        resource.set("CompanyName", "Marcos Venicius");
        resource.set("LegalCopyright", "MIT license");

        if let Err(error) = resource.compile() {
            // An .exe with no icon still runs: better than no build on a
            // machine with no resource compiler.
            println!("cargo:warning=could not embed the icon: {error}");
        }
    }
}
