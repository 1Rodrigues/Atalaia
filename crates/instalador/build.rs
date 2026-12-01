fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_include_paths(vec![std::path::PathBuf::from("../../ui")])
        .with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).unwrap();

    // Ícone e dados do arquivo no Windows (Propriedades → Detalhes, barra de tarefas, UAC).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../instalacao/windows/setup/atalaia.ico");
        let mut recurso = winresource::WindowsResource::new();
        recurso
            .set_icon("../../instalacao/windows/setup/atalaia.ico")
            .set("ProductName", "Atalaia")
            .set(
                "FileDescription",
                "Atalaia - instalação no computador de aluno",
            )
            .set("CompanyName", "Equipe Atalaia (IFRN)")
            .set("LegalCopyright", "Licença MIT");
        recurso.compile().expect("recurso do Windows (ícone)");
    }
}
