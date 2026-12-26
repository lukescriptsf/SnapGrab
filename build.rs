fn main() {
    println!("cargo:rerun-if-changed=assets/snapgrab.ico");
    // Auf Windows (inkl. GitHub Actions) das App-Icon in die .exe einbetten.
    // Bei Cross-Checks auf macOS ohne Windows-SDK-rc.exe wird das Einbetten übersprungen.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && cfg!(target_os = "windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/snapgrab.ico");
        res.compile().expect("Windows-Icon konnte nicht eingebettet werden");
    }
}
