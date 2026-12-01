//! Seleção do renderizador; mantém todos os backends compilados disponíveis.

pub fn configurar() -> Result<(), slint::PlatformError> {
    // No Windows, usa renderização por software por padrão, sem inicializar um contexto OpenGL.
    // SLINT_BACKEND continua permitindo escolher qualquer backend disponível.
    #[cfg(windows)]
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }
    Ok(())
}
