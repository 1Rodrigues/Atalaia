// Painel numa janela nativa com wry + tao (as peças de janela do Tauri).
// Usa o navegador do sistema: WebKitGTK no Linux, WebView2 (Edge) no Windows.
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

fn main() -> wry::Result<()> {
    let url = std::env::args().nth(1).unwrap_or_else(|| "http://127.0.0.1:8080".into());
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Atalaia")
        .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)
        .unwrap();
    let builder = WebViewBuilder::new().with_url(&url);
    #[cfg(target_os = "windows")]
    let _webview = builder.build(&window)?;
    #[cfg(not(target_os = "windows"))]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())?
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}
