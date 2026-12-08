fn main() {
    slint_build::compile_with_config(
        "ui/appwindow.slint",
        slint_build::CompilerConfiguration::new().with_edition((1, 19)),
    )
    .expect("slint_build failed for ui/appwindow.slint (edition 1.19)");
    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR not set by Cargo");
    slint_build::compile_with_output_path(
        "ui/patterns/patterns_showcase.slint",
        std::path::PathBuf::from(out_dir).join("patterns_check.rs"),
        slint_build::CompilerConfiguration::new().with_edition((1, 19)),
    )
    .expect("slint_build failed for ui/patterns/patterns_showcase.slint (edition 1.19)");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=slint-project.json");
}
