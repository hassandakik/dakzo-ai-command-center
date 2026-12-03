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
    tauri_build::build()
}
