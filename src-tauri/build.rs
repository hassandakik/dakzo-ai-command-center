fn main() {
    #[cfg(windows)] {
        println!("cargo:rerun-if-changed=native/appcontainer_runner.cpp");
        cc::Build::new()
            .cpp(true)
            .file("native/appcontainer_runner.cpp")
            .flag_if_supported("/std:c++17")
            .warnings(true)
            .compile("dakzo_appcontainer_runner");
        println!("cargo:rustc-link-lib=userenv");
        println!("cargo:rustc-link-lib=advapi32");
    }
    // The encryption library asks Windows for random numbers; GNU linkers need the name last.
    let target = |k: &str| std::env::var(format!("CARGO_CFG_TARGET_{k}")).unwrap_or_default();
    if target("OS") == "windows" && target("ENV") == "gnu" { println!("cargo:rustc-link-arg=-lbcrypt"); }
    tauri_build::build()
}
