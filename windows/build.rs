#[allow(dead_code)]
#[path = "src/brand.rs"]
mod brand;
mod winres;

fn main() {
    println!("cargo:rerun-if-env-changed=SHANJIE_DIAGNOSTICS_BUILD");
    if std::env::var_os("CARGO_FEATURE_INPUT_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-link-arg-bin=shanjie-diagnostics=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=shanjie-diagnostics=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }
    // TaskDialogIndirect only exists in comctl32 v6, which needs a manifest dependency.
    println!("cargo:rustc-link-arg-bin=featherkey-manager=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=featherkey-manager=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
    // The setup stub's extraction progress is a TaskDialog too.
    println!("cargo:rustc-link-arg-bin=featherkey-setup=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=featherkey-setup=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
    println!("cargo:rerun-if-env-changed=SHANJIE_SETUP_RESOURCE");
    if let Ok(resource) = std::env::var("SHANJIE_SETUP_RESOURCE") {
        println!("cargo:rerun-if-changed={resource}");
        println!("cargo:rustc-link-arg-bin=featherkey-setup={resource}");
    }
    println!("cargo:rerun-if-env-changed=SHANJIE_ICON_RESOURCE");
    if let Ok(resource) = std::env::var("SHANJIE_ICON_RESOURCE") {
        println!("cargo:rerun-if-changed={resource}");
        println!("cargo:rustc-link-arg-cdylib={resource}");
    }
    // COM looks these up by name in the DLL. PRIVATE keeps them out of the
    // import library and preserves the undecorated DLL names on x86 and x64.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rerun-if-changed=src/brand.rs");
        println!("cargo:rerun-if-changed=winres.rs");
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
        let version = (
            env!("CARGO_PKG_VERSION_MAJOR").parse().expect("PE major version fits u16"),
            env!("CARGO_PKG_VERSION_MINOR").parse().expect("PE minor version fits u16"),
            env!("CARGO_PKG_VERSION_PATCH").parse().expect("PE patch version fits u16"),
        );
        for (bin, filename, purpose) in [
            ("", brand::DLL, "輸入法元件"),
            ("featherkey-core", brand::CORE, "常駐核心"),
            ("featherkey-manager", "featherkey-manager.exe", "管理工具"),
            ("featherkey-setup", "Featherkey-Windows-Setup.exe", "安裝程式"),
            ("featherkey-word-helper", "featherkey-word-helper.exe", "加詞工具"),
        ] {
            let is_dll = bin.is_empty();
            let name = if is_dll { brand::FOLDER } else { bin };
            let path = output.join(format!("{name}.version.res"));
            let description = format!("{}{purpose}", brand::NAME);
            let bytes = winres::build_version_res(&winres::VersionInfo {
                version,
                version_str: env!("CARGO_PKG_VERSION"),
                is_dll,
                product_name: brand::NAME,
                file_description: &description,
                internal_name: name,
                legal_copyright: "© 2026 Nanako Tsai 與 BopoMola、Featherkey 貢獻者",
                original_filename: filename,
                prerelease: !env!("CARGO_PKG_VERSION_PRE").is_empty(),
            });
            std::fs::write(&path, bytes).expect("write PE version resource");
            if is_dll {
                println!("cargo:rustc-link-arg-cdylib={}", path.display());
            } else {
                println!("cargo:rustc-link-arg-bin={bin}={}", path.display());
            }
        }

        for symbol in [
            "DllCanUnloadNow",
            "DllGetClassObject",
            "DllRegisterServer",
            "DllUnregisterServer",
        ] {
            println!("cargo:rustc-link-arg-cdylib=/EXPORT:{symbol},PRIVATE");
        }
    }
}
