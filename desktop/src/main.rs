mod app;
mod document;
mod reader;
mod voice;
use relay_desktop::{api, local, model, preview, uploads};
fn main() -> eframe::Result {
    let args = std::env::args().collect::<Vec<_>>();
    if args.iter().any(|a| a == "--document") {
        if let Err(e) = document::run() {
            eprintln!("{e}");
        }
        return Ok(());
    }
    let screenshot = args
        .iter()
        .position(|v| v == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from);
    let demo = args.iter().any(|v| v == "--demo" || v == "--demo-preview");
    let runtime = tokio::runtime::Runtime::new().expect("Unable to start network runtime");
    let handle = runtime.handle().clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Relay")
            .with_app_id("com.chaojibot.relay.mac")
            .with_inner_size([1280., 860.])
            .with_position([40., 80.])
            .with_min_inner_size([860., 560.]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Relay",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, handle, demo, screenshot)))),
    );
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    result
}
