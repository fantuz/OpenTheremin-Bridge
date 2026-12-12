fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var_os("CARGO_FEATURE_WINDOWS_GUI").is_some()
    {
        // The native window library imports Common Controls v6 functions.
        // Embed the dependency so the GUI needs no external manifest or DLL.
        println!("cargo:rustc-link-arg-bin=opentheremin-bridge-gui=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=opentheremin-bridge-gui=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
