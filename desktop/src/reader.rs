//! System WebKit renders documents only. It never receives API credentials or a filesystem API.
use anyhow::Result;
use include_dir::{include_dir, Dir};
use serde_json::Value;
use std::borrow::Cow;
use wry::{
    http::{Request, Response},
    Rect, WebView, WebViewBuilder,
};
static VENDOR: Dir = include_dir!("$CARGO_MANIFEST_DIR/../relayctl/static/vendor");
const PAGE: &str = include_str!("../reader/index.html");
const SCRIPT: &str = include_str!("../reader/reader.js");
const STYLE: &str = include_str!("../reader/style.css");
const ORIGIN: &str = "relay://localhost/reader";

pub struct Reader {
    view: WebView,
    payload: String,
}
impl Reader {
    pub fn new(frame: &eframe::Frame, callback: impl Fn(Value) + 'static) -> Result<Self> {
        let view = WebViewBuilder::new()
            .with_url(ORIGIN)
            .with_incognito(true)
            .with_initialization_script("window.relayErrors=[];window.addEventListener('error',e=>window.relayErrors.push(e.message));window.addEventListener('unhandledrejection',e=>window.relayErrors.push(String(e.reason)));")
            .with_custom_protocol("relay".into(), move |_, request| resource(request))
            .with_ipc_handler(move |request| {
                // WebKit supplies the sending frame URL. The untrusted HTML iframe is about:srcdoc,
                // never this origin, so it cannot call the native bridge.
                if *request.uri() != ORIGIN || request.body().len() > 65536 {
                    return;
                }
                if let Ok(value) = serde_json::from_str(request.body()) {
                    callback(value);
                }
            })
            .with_navigation_handler(|url| {
                url == ORIGIN || url == "about:blank" || url == "about:srcdoc"
            })
            .build_as_child(frame)?;
        Ok(Self {
            view,
            payload: String::new(),
        })
    }
    pub fn show(
        &mut self,
        rect: eframe::egui::Rect,
        payload: &Value,
        pixels_per_point: f32,
    ) -> Result<()> {
        self.view.set_bounds(Rect {
            position: wry::dpi::PhysicalPosition::new(
                (rect.left() * pixels_per_point) as i32,
                (rect.top() * pixels_per_point) as i32,
            )
            .into(),
            size: wry::dpi::PhysicalSize::new(
                (rect.width() * pixels_per_point) as u32,
                (rect.height() * pixels_per_point) as u32,
            )
            .into(),
        })?;
        self.view.set_visible(true)?;
        let value = serde_json::to_string(payload)?;
        if value != self.payload {
            self.view
                .evaluate_script(&format!("window.relayUpdate?.({value})"))?;
            self.payload = value;
        }
        Ok(())
    }
    pub fn inspect(&self) {
        let _ = self.view.evaluate_script_with_callback("JSON.stringify({url:location.href,ready:typeof window.relayUpdate,articles:document.querySelectorAll('article').length,math:document.querySelectorAll('.katex').length,diagrams:document.querySelectorAll('.diagram svg').length,errors:window.relayErrors,content:document.body.innerText.slice(0,80)})", |result| eprintln!("reader-check {result}"));
    }
    pub fn screenshot(&self, path: &std::path::Path) {
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
        use objc2_foundation::{NSDictionary, NSError, NSString};
        use wry::WebViewExtMacOS;
        let destination = path.to_string_lossy().into_owned();
        let completion = block2::RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
            // WebKit retains the callback and supplies an image for this snapshot only.
            unsafe {
                if let Some(image) = image.as_ref() {
                    if let Some(tiff) = image.TIFFRepresentation() {
                        if let Some(bitmap) = NSBitmapImageRep::imageRepWithData(&tiff) {
                            if let Some(png) = bitmap.representationUsingType_properties(
                                NSBitmapImageFileType::PNG,
                                &NSDictionary::new(),
                            ) {
                                png.writeToFile_atomically(&NSString::from_str(&destination), true);
                            }
                        }
                    }
                }
            }
        });
        unsafe {
            self.view
                .webview()
                .takeSnapshotWithConfiguration_completionHandler(None, &completion);
        }
    }
    pub fn hide(&self) {
        let _ = self.view.set_visible(false);
    }
    pub fn ready(&mut self) {
        self.payload.clear();
    }
    pub fn image(&self, id: &str, data: &str) {
        let _ = self.view.evaluate_script(&format!(
            "window.relayImage?.({},{})",
            serde_json::to_string(id).unwrap(),
            serde_json::to_string(data).unwrap()
        ));
    }
}
fn resource(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    let (mime, data): (&str, Option<&'static [u8]>) = match path {
        "/reader" => ("text/html; charset=utf-8", Some(PAGE.as_bytes())),
        "/reader.js" => ("text/javascript", Some(SCRIPT.as_bytes())),
        "/style.css" => ("text/css", Some(STYLE.as_bytes())),
        "/math.js" => (
            "text/javascript",
            Some(include_bytes!("../../relayctl/static/math.js")),
        ),
        _ => {
            let mime = if path.ends_with(".js") || path.ends_with(".mjs") {
                "text/javascript"
            } else if path.ends_with(".css") {
                "text/css"
            } else if path.ends_with(".woff2") {
                "font/woff2"
            } else {
                "application/octet-stream"
            };
            (
                mime,
                path.strip_prefix("/vendor/")
                    .and_then(|p| VENDOR.get_file(p))
                    .map(|f| f.contents()),
            )
        }
    };
    let csp="default-src 'none'; script-src relay: 'unsafe-inline'; style-src relay: 'unsafe-inline'; img-src data: blob: https:; font-src relay:; connect-src relay:; frame-src about: data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'";
    Response::builder()
        .status(if data.is_some() { 200 } else { 404 })
        .header("Content-Type", mime)
        .header("Content-Security-Policy", csp)
        .header("Access-Control-Allow-Origin", "*")
        .body(Cow::Borrowed(data.unwrap_or(b"Not found")))
        .unwrap()
}
