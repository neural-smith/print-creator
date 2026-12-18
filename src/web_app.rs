//! Browser entry point for the GPUI web platform.
//!
//! The same `PrintCreatorView` runs on desktop and in the browser; this
//! module only owns the edges that differ: the exported `run()` the page
//! loader calls, embedded fonts (the web platform ships no font database),
//! the JS file pickers/downloads bridge, and routing imported files into
//! the retained view entity.

use std::{borrow::Cow, cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use wasm_bindgen::prelude::*;

use crate::{
    gui::PrintCreatorView,
    theme::{self, Flavor},
    web_assets, web_output,
};

thread_local! {
    static APPLICATION: RefCell<Option<ApplicationHandle>> = const { RefCell::new(None) };
    static VIEW: RefCell<Option<Entity<PrintCreatorView>>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = pcOpenPhotos)]
    fn open_photos_js();
    #[wasm_bindgen(js_namespace = window, js_name = pcOpenProject)]
    fn open_project_js();
    #[wasm_bindgen(js_namespace = window, js_name = pcOpenTemplates)]
    fn open_templates_js();
    #[wasm_bindgen(js_namespace = window, js_name = pcDownload)]
    fn download_file_js(name: &str, mime: &str, bytes: &[u8]);
}

pub(crate) fn open_photos() {
    open_photos_js();
}
pub(crate) fn open_project() {
    open_project_js();
}
pub(crate) fn open_templates() {
    open_templates_js();
}
pub(crate) fn download_file(name: &str, mime: &str, bytes: &[u8]) {
    download_file_js(name, mime, bytes);
}

/// The browser's preferred color scheme, used to resolve `Appearance::System`.
pub(crate) fn prefers_color_scheme() -> Option<Flavor> {
    let window = web_sys::window()?;
    let query = window.match_media("(prefers-color-scheme: dark)").ok()??;
    Some(if query.matches() {
        Flavor::Mocha
    } else {
        Flavor::Latte
    })
}

fn with_view(f: impl FnOnce(&mut PrintCreatorView, &mut Window, &mut Context<PrintCreatorView>)) {
    APPLICATION.with(|slot| {
        let handle = slot.borrow();
        let Some(handle) = handle.as_ref() else {
            return;
        };
        let Some(view) = VIEW.with(|v| v.borrow().clone()) else {
            return;
        };
        handle.update(|cx| {
            let Some(window) = cx.windows().first().cloned() else {
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| f(view, window, cx));
            });
        });
    });
}

#[wasm_bindgen]
pub fn import_image(name: String, data: Vec<u8>) -> Result<(), JsValue> {
    let path = web_assets::insert(&name, data).map_err(|e| JsValue::from_str(&format!("{e:#}")))?;
    with_view(|view, window, cx| view.add_web_image(path, window, cx));
    Ok(())
}

#[wasm_bindgen]
pub fn import_project(data: Vec<u8>) {
    match web_output::load_project(&data) {
        Ok(job) => {
            for path in web_assets::paths() {
                if !job.photos.iter().any(|photo| photo.path == path) {
                    web_assets::remove(&path);
                }
            }
            with_view(|view, window, cx| view.apply_web_project(job, window, cx));
        }
        Err(error) => {
            with_view(|view, _window, cx| {
                view.show_error(format!("Couldn't open that project. {error:#}"), cx)
            });
        }
    }
}

#[wasm_bindgen]
pub fn import_template_xml(xml: String) {
    with_view(|view, window, cx| view.apply_web_templates(&xml, window, cx));
}

#[cfg(target_family = "wasm")]
fn web_application() -> Application {
    use gpui_kit::web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    let platform = Rc::new(WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    ));
    let http_client = Arc::new(platform.fetch_http_client());
    Application::with_platform(platform).with_http_client(http_client)
}

#[wasm_bindgen]
pub fn run(endpoint: Option<String>) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();

    #[cfg(target_family = "wasm")]
    gpui_kit::platform::web_init();
    #[cfg(not(target_family = "wasm"))]
    let app = gpui_kit::application();
    #[cfg(target_family = "wasm")]
    let app = web_application();

    // Icons are fetched on demand from `<endpoint>/assets/icons/...` on the
    // web (the desktop bundle embeds them). The page loader passes its own
    // directory URL without a trailing slash.
    let app = app.with_assets(crate::gui::AppAssets::new(
        endpoint.unwrap_or_default(),
    ));

    let launch = move |cx: &mut App| {
        gpui_kit::init(cx);

        // The web platform starts with no font database. Inter carries the
        // UI text; IBM Plex Sans must exist under that family name because
        // the platform resolves GPUI's `.SystemUIFont` alias to it, and text
        // measured before the first frame would otherwise panic.
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
                Cow::Borrowed(
                    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
                ),
            ])
            .map_err(|e| format!("font loading failed: {e}"))
            .expect("bundled web fonts must load");

        theme::apply_flavor(cx, Flavor::Mocha);
        Theme::update(cx, |theme| {
            theme.font_family = "Inter".into();
            theme.mono_font_family = "IBM Plex Sans".into();
        });

        crate::gui::bind_keys(cx);

        let opening = gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            window.set_window_title(crate::APP_NAME);
            cx.new(|cx| PrintCreatorView::new(window, cx))
        });
        cx.spawn(async move |cx| match opening.await {
            Ok((_window, view)) => {
                VIEW.with(|slot| *slot.borrow_mut() = Some(view));
            }
            Err(e) => {
                let _ = cx;
                web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|doc| doc.get_element_by_id("startup-status"))
                    .map(|node| {
                        node.set_text_content(Some(&format!(
                            "Unable to start Print Creator: {e:?}"
                        )))
                    });
            }
        })
        .detach();
    };

    #[cfg(target_family = "wasm")]
    APPLICATION.with(|slot| *slot.borrow_mut() = Some(app.run_embedded(launch)));
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = app;
        // Native builds never call run(); keep the signature for the loader.
    }
    Ok(())
}
