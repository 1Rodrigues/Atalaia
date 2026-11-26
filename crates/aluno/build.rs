fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_include_paths(vec![std::path::PathBuf::from("../../ui")])
        .with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).unwrap();
}
