use std::path::PathBuf;

fn main() -> Result<(), slint_build::CompileError> {
    println!("cargo:rerun-if-changed=../allbase-core/ui/theme.slint");
    println!("cargo:rerun-if-changed=ui/exe_helper.slint");

    let config = slint_build::CompilerConfiguration::new()
        .with_edition((1, 19))
        .with_include_paths(vec![PathBuf::from("../allbase-core/ui")]);

    slint_build::compile_with_config("ui/exe_helper.slint", config)
}
