//! Print Creator as a GPUI Kit view, shared by the desktop and browser apps.
//!
//! State ownership follows the GPUI model: this entity owns the `PrintJob`
//! plus every retained control state (`InputState`, `SelectState`,
//! `SliderState`, `ColorPickerState`), created in `new()` — never in
//! `render()` — with subscriptions retained here. Programmatic sync back
//! into controls uses `set_value`/`set_selected_value`, which emit no change
//! event, so model and controls cannot feed back into each other.
//!
//! Background work (preview rendering, export, folder scanning) runs as
//! `Task`s stored on the view; dropping a task cancels it, so fields hold
//! the handles. Preview results are keyed by a revision of the job fields
//! that affect the page image, and stale results are discarded.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::assets::IconName;
use gpui_kit::base::{h_flex, v_flex};
// Toolbar menus and export notifications exist only on the desktop target.
use gpui_kit::base::{ElementExt as _, StyledExt as _};
use gpui_kit::component::{
    accordion::Accordion,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    form::{Field, Form},
    input::{Input, InputEvent, InputState, NumberInput},
    pagination::Pagination,
    radio::RadioGroup,
    select::{Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
    spinner::Spinner,
    status_bar::StatusBar,
    ActiveTheme, Disableable, Icon, IndexPath, Sizable, WindowExt,
};
#[cfg(not(target_arch = "wasm32"))]
use gpui_kit::component::{button::DropdownButton, notification::Notification};
use gpui_kit::component::{
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    searchable_list::{SearchableListItem, SearchableVec},
};
use gpui_kit::*;

use crate::{
    model::{
        CaptionType, ConflictRule, CropMode, ImageFormat, Layout, OutputTarget, Page, Photo,
        PrintJob, RectMm,
    },
    presets::PresetStore,
    render,
    template::{self, TemplateDef},
    theme::{self, Appearance, Flavor},
};
use crate::{tr, trf, trn};

#[cfg(not(target_arch = "wasm32"))]
use crate::{output, paths};

// Only the icons this app uses beyond GPUI Kit's default component bundle
// (which covers everything the components themselves draw). Embedding the
// full 1,830-icon catalog via `AllAssets` would add ~7 MB to the binary
// for six icons.
gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [Download, ImagePlus, Printer, RotateCcw, Save, X]
);

/// Asset source: the six extra icons above, then GPUI Kit's default bundle
/// (embedded on desktop, fetched from the endpoint on the web).
pub struct AppAssets {
    fallback: gpui_kit::assets::Assets,
}

impl AppAssets {
    pub fn new(endpoint: impl Into<SharedString>) -> Self {
        Self {
            fallback: gpui_kit::assets::Assets::new(endpoint),
        }
    }
}

/// Author avatar shown in the About dialog (fetched once from
/// https://github.com/fptbb.png and embedded for offline use).
const AUTHOR_AVATAR: &[u8] = include_bytes!("../../assets/icons/author-avatar.png");
pub const AUTHOR_AVATAR_KEY: &str = "author-avatar.png";

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if path == AUTHOR_AVATAR_KEY {
            return Ok(Some(std::borrow::Cow::Borrowed(AUTHOR_AVATAR)));
        }
        if let Ok(Some(bytes)) = ExtraIcons.load(path) {
            return Ok(Some(bytes));
        }
        self.fallback.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut out = ExtraIcons.list(path)?;
        for item in self.fallback.list(path)? {
            if !out.contains(&item) {
                out.push(item);
            }
        }
        Ok(out)
    }
}

gpui_kit::actions!(
    print_creator_app,
    [
        ExportPrint,
        AddPhotos,
        AddFolder,
        ImportTemplates,
        LoadJob,
        SaveJobFile,
        SaveTemplateXml
    ]
);

mod view;

pub const IS_WEB: bool = cfg!(target_arch = "wasm32");

const PAGE_PRESETS: [&str; 15] = [
    "A0",
    "A1",
    "A2",
    "A3",
    "A4",
    "A5",
    "A6",
    "Letter",
    "Legal",
    "Tabloid",
    "9x13",
    "10x15",
    "13x18",
    "20x25",
    "20.32x25.4",
];

#[derive(Clone, Copy, PartialEq)]
enum NumField {
    PageW,
    PageH,
    Dpi,
    Rows,
    Cols,
    Margin,
    Gap,
    PhotosPerPage,
    CaptionSizeCm,
}

#[derive(Clone, Copy, PartialEq)]
enum TextField {
    CaptionCustom,
    FontFamily,
    OutputPath,
    PrinterName,
}

#[derive(Clone, Copy, PartialEq)]
enum FrameField {
    X,
    Y,
    W,
    H,
}

#[derive(Clone, Copy, PartialEq)]
enum SelectTag {
    Appearance,
    Language,
    PagePreset,
    Template,
    CaptionKind,
    OutputTarget,
    ImageFormat,
    Conflict,
}

#[derive(Clone)]
struct LabeledItem {
    label: SharedString,
    value: SharedString,
}

impl SearchableListItem for LabeledItem {
    type Value = SharedString;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.value
    }
    fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        self.label.to_lowercase().contains(&q) || self.value.to_lowercase().contains(&q)
    }
}

#[derive(Clone)]
struct PageItem {
    name: SharedString,
    dims: SharedString,
}

impl SearchableListItem for PageItem {
    type Value = SharedString;
    fn title(&self) -> SharedString {
        self.dims.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.name
    }
    fn matches(&self, query: &str) -> bool {
        self.name.to_lowercase().contains(&query.to_lowercase())
    }
}

#[derive(Clone)]
struct TemplateItem {
    name: SharedString,
    label: SharedString,
}

impl SearchableListItem for TemplateItem {
    type Value = SharedString;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.name
    }
    fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        self.label.to_lowercase().contains(&q) || self.name.to_lowercase().contains(&q)
    }
}

struct PhotoUi {
    id: u64,
    copies: Entity<InputState>,
    caption: Entity<InputState>,
    zoom: Entity<SliderState>,
    focal_x: Entity<SliderState>,
    focal_y: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
}

struct FrameUi {
    id: u64,
    x: Entity<InputState>,
    y: Entity<InputState>,
    w: Entity<InputState>,
    h: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq)]
enum DialogKind {
    AddImages,
    AddFolder,
    ImportTemplates,
    ExportTemplate,
    SaveJob,
    LoadJob,
    FontFile,
    OutputPdf,
    OutputFolder,
}

pub struct PrintCreatorView {
    job: PrintJob,
    templates: Vec<TemplateDef>,
    focus: FocusHandle,

    // Fixed editors (created once in `new`).
    in_page_w: Entity<InputState>,
    in_page_h: Entity<InputState>,
    in_dpi: Entity<InputState>,
    in_rows: Entity<InputState>,
    in_cols: Entity<InputState>,
    in_margin: Entity<InputState>,
    in_gap: Entity<InputState>,
    in_photos_per_page: Entity<InputState>,
    in_caption_custom: Entity<InputState>,
    in_font_family: Entity<InputState>,
    in_caption_size: Entity<InputState>,
    in_output_path: Entity<InputState>,
    in_printer: Entity<InputState>,
    in_preset_name: Entity<InputState>,
    preset_name: String,
    save_preset_default: bool,
    presets: PresetStore,
    color_bg: Entity<ColorPickerState>,
    color_caption: Entity<ColorPickerState>,
    slider_backdrop: Entity<SliderState>,
    slider_jpeg: Entity<SliderState>,
    slider_web_dpi: Entity<SliderState>,

    sel_appearance: Entity<SelectState<SearchableVec<LabeledItem>>>,
    sel_language: Entity<SelectState<SearchableVec<LabeledItem>>>,
    language_choice: Option<String>,
    sel_page: Entity<SelectState<SearchableVec<PageItem>>>,
    sel_template: Entity<SelectState<SearchableVec<TemplateItem>>>,
    sel_caption_kind: Entity<SelectState<SearchableVec<LabeledItem>>>,
    sel_output_target: Entity<SelectState<SearchableVec<LabeledItem>>>,
    sel_image_format: Entity<SelectState<SearchableVec<LabeledItem>>>,
    sel_conflict: Entity<SelectState<SearchableVec<LabeledItem>>>,

    photo_uis: Vec<PhotoUi>,
    frame_uis: Vec<FrameUi>,
    next_id: u64,
    selected_photo_id: Option<u64>,
    // Accordion sections are controlled components: the view owns which
    // sections are open (indices into the inspector accordion) and which
    // template-frame editors are expanded (frame ids).
    open_sections: Vec<usize>,
    open_frames: Vec<u64>,

    preview_page: usize,
    preview_image: Option<Arc<RenderImage>>,
    preview_size: (u32, u32),
    // Last measured preview-surface size; the image is sized explicitly
    // from it (see render_preview) because GPUI's img ObjectFit path mixes
    // device and logical pixels and overflows at scale factors != 1.0.
    preview_area: Option<Size<Pixels>>,
    preview_key: String,
    preview_pending: bool,
    preview_deferred: bool,
    preview_task: Option<Task<()>>,

    status: String,
    status_is_error: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    recent_image_dir: PathBuf,
    pdf_path: PathBuf,
    image_dir: PathBuf,

    appearance: Appearance,
    applied_flavor: Option<Flavor>,
    #[cfg(target_arch = "wasm32")]
    desktop_theme_initial: Option<Flavor>,
    #[cfg(not(target_arch = "wasm32"))]
    desktop_theme: Option<Flavor>,
    #[cfg(not(target_arch = "wasm32"))]
    desktop_theme_rx: std::sync::mpsc::Receiver<Option<Flavor>>,
    #[cfg(not(target_arch = "wasm32"))]
    _theme_task: Option<Task<()>>,

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    export_task: Option<Task<()>>,
    exporting: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    import_task: Option<Task<()>>,
    importing: bool,
    #[cfg(not(target_arch = "wasm32"))]
    dialog_task: Option<Task<()>>,
    #[cfg(not(target_arch = "wasm32"))]
    dialog_pending: bool,

    _subscriptions: Vec<Subscription>,
}

#[cfg(not(target_arch = "wasm32"))]
fn default_images_dir() -> PathBuf {
    paths::default_images_dir()
}
#[cfg(target_arch = "wasm32")]
fn default_images_dir() -> PathBuf {
    PathBuf::from(".")
}
#[cfg(not(target_arch = "wasm32"))]
fn documents_dir() -> PathBuf {
    paths::documents_dir()
}
#[cfg(target_arch = "wasm32")]
fn documents_dir() -> PathBuf {
    PathBuf::from(".")
}

fn bnd(origin: Point<Pixels>, size: Size<Pixels>) -> Bounds<Pixels> {
    Bounds { origin, size }
}

fn cm_text(mm: f32) -> String {
    format!("{:.2}", mm / 10.0)
}

fn parse_num(entity: &Entity<InputState>, cx: &App) -> Option<f32> {
    entity.read(cx).value().trim().parse::<f32>().ok()
}

fn set_text(entity: &Entity<InputState>, text: &str, window: &mut Window, cx: &mut App) {
    if entity.read(cx).value().as_str() != text {
        entity.update(cx, |state, cx| {
            state.set_value(text.to_string(), window, cx)
        });
    }
}

fn rgb_to_hsla(r: u8, g: u8, b: u8) -> Hsla {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 {
        0.0
    } else if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        (((g - b) / d) % 6.0 + 6.0) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    Hsla { h, s, l, a: 1.0 }
}

fn hsla_to_hex(c: Hsla) -> String {
    let rgba = c.to_rgb();
    format!(
        "#{:02X}{:02X}{:02X}",
        (rgba.r * 255.0).round() as u8,
        (rgba.g * 255.0).round() as u8,
        (rgba.b * 255.0).round() as u8
    )
}

fn hex_to_hsla(hex: &str) -> Hsla {
    match crate::model::parse_color(hex) {
        Ok([r, g, b]) => rgb_to_hsla(r, g, b),
        Err(_) => rgb_to_hsla(255, 255, 255),
    }
}

fn page_preset_name(page: Page) -> String {
    for name in PAGE_PRESETS {
        if let Some(p) = Page::from_name(name) {
            if (p.width_mm - page.width_mm).abs() < 0.02
                && (p.height_mm - page.height_mm).abs() < 0.02
            {
                return name.replace('x', " × ");
            }
        }
    }
    tr!("Custom").into()
}

fn output_target_name(target: OutputTarget) -> &'static str {
    match target {
        OutputTarget::Pdf => tr!("PDF file"),
        OutputTarget::Images => tr!("Page images"),
        OutputTarget::Gimp => tr!("GIMP pages"),
        OutputTarget::Printer => tr!("Printer (CUPS)"),
    }
}

fn export_action_label(target: OutputTarget) -> &'static str {
    match target {
        OutputTarget::Pdf => tr!("Export PDF"),
        OutputTarget::Images => tr!("Export pages"),
        OutputTarget::Gimp => tr!("Export to GIMP"),
        OutputTarget::Printer => tr!("Print"),
    }
}

fn template_items(templates: &[TemplateDef]) -> Vec<TemplateItem> {
    templates
        .iter()
        .map(|t| TemplateItem {
            name: SharedString::from(t.name.clone()),
            label: SharedString::from(trf!(
                "{label} — {width} × {height} cm ({photos})",
                label = t.label,
                width = format!("{:.2}", t.paper.width_mm / 10.0),
                height = format!("{:.2}", t.paper.height_mm / 10.0),
                photos = crate::i18n::fill(
                    trn!("{count} photo", "{count} photos", t.slots.len() as u64),
                    &[("count", t.slots.len().to_string())]
                )
            )),
        })
        .collect()
}

fn labeled_items(pairs: &[(&str, &str)]) -> Vec<LabeledItem> {
    pairs
        .iter()
        .map(|(label, value)| LabeledItem {
            label: SharedString::from(*label),
            value: SharedString::from(*value),
        })
        .collect()
}

fn appearance_items() -> Vec<LabeledItem> {
    labeled_items(&[
        (Appearance::System.label(), "system"),
        (Appearance::Dark.label(), "dark"),
        (Appearance::Light.label(), "light"),
    ])
}

fn caption_kind_items() -> Vec<LabeledItem> {
    labeled_items(&[
        (tr!("No captions"), "none"),
        (tr!("Filename"), "filename"),
        (tr!("EXIF date/time"), "datetime"),
        (tr!("EXIF comment"), "comment"),
        (tr!("Custom text"), "custom"),
    ])
}

fn output_target_items() -> Vec<LabeledItem> {
    labeled_items(&[
        (output_target_name(OutputTarget::Pdf), "pdf"),
        (output_target_name(OutputTarget::Images), "images"),
        (output_target_name(OutputTarget::Gimp), "gimp"),
        (output_target_name(OutputTarget::Printer), "printer"),
    ])
}

fn image_format_items() -> Vec<LabeledItem> {
    labeled_items(&[("PNG", "png"), ("JPEG", "jpeg"), ("TIFF", "tiff")])
}

fn conflict_items() -> Vec<LabeledItem> {
    labeled_items(&[
        (tr!("Overwrite"), "overwrite"),
        (tr!("Skip existing"), "skip"),
        (tr!("Rename"), "rename"),
        (tr!("Error"), "error"),
    ])
}

fn language_items() -> Vec<LabeledItem> {
    let mut items = vec![LabeledItem {
        label: SharedString::from(crate::tr!("Follow system")),
        value: SharedString::from("system"),
    }];
    for locale in crate::i18n::available() {
        items.push(LabeledItem {
            label: SharedString::from(locale.name),
            value: SharedString::from(locale.id),
        });
    }
    items
}

/// Replace a select's items in the current language, keeping its value.
fn reset_labeled_select(
    entity: &Entity<SelectState<SearchableVec<LabeledItem>>>,
    items: Vec<LabeledItem>,
    window: &mut Window,
    cx: &mut App,
) {
    let current = entity.read(cx).selected_value().cloned();
    entity.update(cx, |state, cx| {
        state.set_items(SearchableVec::new(items), window, cx);
        if let Some(value) = current {
            state.set_selected_value(&value, window, cx);
        }
    });
}

fn selected_row<T>(items: &[T], value: &str, value_of: impl Fn(&T) -> &str) -> Option<IndexPath> {
    items
        .iter()
        .position(|it| value_of(it) == value)
        .map(|ix| IndexPath::default().row(ix))
}

impl PrintCreatorView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Resolve the interface language before building any control:
        // an explicit saved choice wins, otherwise the desktop environment
        // variables or browser preferences decide (see i18n::resolve_startup).
        let (_startup_locale, language_choice) = crate::i18n::resolve_startup();
        // GPUI Component's own strings follow the same locale.
        gpui_kit::component::set_locale(crate::i18n::current().bcp47);
        // A saved default profile replaces the stock job; photos it mentions
        // that are gone (moved file, browser session without the import) are
        // dropped so the document stays valid.
        let presets = PresetStore::load();
        let default_preset = presets.default_job();
        let mut job = match &default_preset {
            Some((_, job)) => {
                let mut job = job.clone();
                job.photos
                    .retain(|photo| crate::metadata::photo_is_available(&photo.path));
                job
            }
            None => {
                let mut job = PrintJob::default();
                if IS_WEB {
                    job.dpi = 150;
                    job.output.preserve_original_quality = true;
                    job.output.path = PathBuf::from("print-layout.pdf");
                }
                job
            }
        };
        let _ = &mut job;
        let startup_status = if let Some(error) = &presets.load_error {
            (error.clone(), true)
        } else if let Some((name, _)) = &default_preset {
            (trf!("Loaded default preset “{name}”", name = name), false)
        } else if IS_WEB {
            (
                tr!("Import photos or drag them onto the page").into(),
                false,
            )
        } else {
            (tr!("Add photos to build your first layout").into(), false)
        };
        let templates = template::builtin();
        let focus = cx.focus_handle().tab_stop(true);

        let num = |window: &mut Window,
                   cx: &mut Context<Self>,
                   value: &str,
                   step: f64,
                   min: f64,
                   max: f64| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.to_string())
                    .step(step)
                    .min(min)
                    .max(max)
            })
        };
        let text = |window: &mut Window, cx: &mut Context<Self>, value: &str, hint: &str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.to_string())
                    .placeholder(hint.to_string())
            })
        };

        let in_page_w = num(window, cx, &cm_text(job.page.width_mm), 0.05, 0.5, 200.0);
        let in_page_h = num(window, cx, &cm_text(job.page.height_mm), 0.05, 0.5, 200.0);
        let in_dpi = num(window, cx, &job.dpi.to_string(), 1.0, 36.0, 1200.0);
        let in_rows = num(window, cx, "2", 1.0, 1.0, 50.0);
        let in_cols = num(window, cx, "2", 1.0, 1.0, 50.0);
        let in_margin = num(window, cx, &cm_text(7.0), 0.05, 0.0, 20.0);
        let in_gap = num(window, cx, &cm_text(3.0), 0.05, 0.0, 20.0);
        let in_photos_per_page = num(window, cx, "4", 1.0, 1.0, 100.0);
        let in_caption_custom = text(
            window,
            cx,
            &job.caption.custom.clone(),
            "{filename} — {date}",
        );
        let in_font_family = text(window, cx, &job.caption.font_family.clone(), "Sans");
        let in_caption_size = num(
            window,
            cx,
            &format!("{:.2}", job.caption.size_pt * 2.54 / 72.0),
            0.01,
            0.035,
            5.08,
        );
        let in_output_path = text(
            window,
            cx,
            &job.output.path.to_string_lossy(),
            if IS_WEB {
                "print-layout.pdf"
            } else {
                tr!("Choose a PDF filename")
            },
        );
        let in_printer = text(
            window,
            cx,
            job.output.printer_name.as_deref().unwrap_or(""),
            tr!("System default printer"),
        );
        let in_preset_name = text(window, cx, "", tr!("Preset name"));

        let color_bg = cx.new(|cx| {
            ColorPickerState::new(window, cx).default_value(hex_to_hsla(&job.background.clone()))
        });
        let color_caption = cx.new(|cx| {
            ColorPickerState::new(window, cx)
                .default_value(hex_to_hsla(&job.caption.text_color.clone()))
        });

        let slider_backdrop = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(255.0)
                .step(1.0)
                .default_value(job.caption.backdrop_opacity as f32)
        });
        let slider_jpeg = cx.new(|_| {
            SliderState::new()
                .min(1.0)
                .max(100.0)
                .step(1.0)
                .default_value(job.output.jpeg_quality as f32)
        });
        let slider_web_dpi = cx.new(|_| {
            SliderState::new()
                .min(72.0)
                .max(600.0)
                .step(1.0)
                .default_value(job.dpi as f32)
        });

        let appearance = Appearance::System;
        let sel_appearance = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(appearance_items()),
                Some(IndexPath::default().row(0)),
                window,
                cx,
            )
        });
        let language_items = language_items();
        let language_index = language_choice
            .as_deref()
            .and_then(|choice| {
                language_items
                    .iter()
                    .position(|item| item.value.as_ref() == choice)
            })
            .map(|ix| IndexPath::default().row(ix))
            .or(Some(IndexPath::default().row(0)));
        let sel_language = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(language_items),
                language_index,
                window,
                cx,
            )
        });
        let page_items: Vec<PageItem> = PAGE_PRESETS
            .iter()
            .filter_map(|name| {
                Page::from_name(name).map(|p| PageItem {
                    name: SharedString::from(*name),
                    dims: SharedString::from(format!(
                        "{} — {:.2} × {:.2} cm",
                        name.replace('x', " × "),
                        p.width_mm / 10.0,
                        p.height_mm / 10.0
                    )),
                })
            })
            .collect();
        let sel_page = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(page_items.clone()),
                selected_row(&page_items, "A4", |it| &it.name),
                window,
                cx,
            )
            .searchable(true)
        });
        let t_items = template_items(&templates);
        let sel_template = cx.new(|cx| {
            SelectState::new(SearchableVec::new(t_items), None, window, cx).searchable(true)
        });
        let sel_caption_kind = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(caption_kind_items()),
                Some(IndexPath::default().row(0)),
                window,
                cx,
            )
        });
        let sel_output_target = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(output_target_items()),
                Some(IndexPath::default().row(0)),
                window,
                cx,
            )
        });
        let sel_image_format = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(image_format_items()),
                Some(IndexPath::default().row(0)),
                window,
                cx,
            )
        });
        let sel_conflict = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(conflict_items()),
                // Matches the model's safe default (see model::Output).
                Some(IndexPath::default().row(2)),
                window,
                cx,
            )
        });

        let mut view = Self {
            pdf_path: job.output.path.clone(),
            image_dir: default_images_dir(),
            recent_image_dir: documents_dir(),
            job,
            templates,
            focus,
            in_page_w,
            in_page_h,
            in_dpi,
            in_rows,
            in_cols,
            in_margin,
            in_gap,
            in_photos_per_page,
            in_caption_custom,
            in_font_family,
            in_caption_size,
            in_output_path,
            in_printer,
            in_preset_name,
            preset_name: String::new(),
            save_preset_default: false,
            presets,
            color_bg,
            color_caption,
            slider_backdrop,
            slider_jpeg,
            slider_web_dpi,
            sel_appearance,
            sel_language,
            language_choice,
            sel_page,
            sel_template,
            sel_caption_kind,
            sel_output_target,
            sel_image_format,
            sel_conflict,
            photo_uis: Vec::new(),
            frame_uis: Vec::new(),
            next_id: 1,
            selected_photo_id: None,
            open_sections: vec![0, 1],
            open_frames: Vec::new(),
            preview_page: 0,
            preview_image: None,
            preview_size: (0, 0),
            preview_area: None,
            preview_key: String::new(),
            preview_pending: false,
            preview_deferred: false,
            preview_task: None,
            status: startup_status.0,
            status_is_error: startup_status.1,
            appearance,
            applied_flavor: None,
            #[cfg(target_arch = "wasm32")]
            desktop_theme_initial: None,
            #[cfg(not(target_arch = "wasm32"))]
            desktop_theme: None,
            #[cfg(not(target_arch = "wasm32"))]
            desktop_theme_rx: theme::watch_desktop(),
            #[cfg(not(target_arch = "wasm32"))]
            _theme_task: None,
            export_task: None,
            exporting: false,
            import_task: None,
            importing: false,
            #[cfg(not(target_arch = "wasm32"))]
            dialog_task: None,
            #[cfg(not(target_arch = "wasm32"))]
            dialog_pending: false,
            _subscriptions: Vec::new(),
        };

        view._subscriptions = view.subscribe_fixed(window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            view.desktop_theme_initial = crate::web_app::prefers_color_scheme();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            view.start_theme_task(cx);
        }
        // Startup restored a job from a default preset: build the editors for
        // its photos/frames (buttons that add or load do this themselves).
        if !view.job.photos.is_empty() {
            view.rebuild_photo_uis(window, cx);
        }
        if matches!(view.job.layout, Layout::Template { .. }) {
            view.rebuild_frame_uis(window, cx);
        }
        view.apply_appearance(window, cx);
        view.sync_all(window, cx);
        view
    }

    fn subscribe_fixed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut subs = Vec::new();
        let num_fields: [(Entity<InputState>, NumField); 9] = [
            (self.in_page_w.clone(), NumField::PageW),
            (self.in_page_h.clone(), NumField::PageH),
            (self.in_dpi.clone(), NumField::Dpi),
            (self.in_rows.clone(), NumField::Rows),
            (self.in_cols.clone(), NumField::Cols),
            (self.in_margin.clone(), NumField::Margin),
            (self.in_gap.clone(), NumField::Gap),
            (self.in_photos_per_page.clone(), NumField::PhotosPerPage),
            (self.in_caption_size.clone(), NumField::CaptionSizeCm),
        ];
        for (entity, field) in num_fields {
            subs.push(
                cx.subscribe_in(&entity, window, move |this, state, event, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.on_num_changed(field, state, window, cx);
                    }
                }),
            );
        }
        let text_fields: [(Entity<InputState>, TextField); 4] = [
            (self.in_caption_custom.clone(), TextField::CaptionCustom),
            (self.in_font_family.clone(), TextField::FontFamily),
            (self.in_output_path.clone(), TextField::OutputPath),
            (self.in_printer.clone(), TextField::PrinterName),
        ];
        for (entity, field) in text_fields {
            subs.push(
                cx.subscribe_in(&entity, window, move |this, state, event, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = state.read(cx).value().to_string();
                        this.on_text_changed(field, value, cx);
                    }
                }),
            );
        }
        subs.push(cx.subscribe_in(
            &self.in_preset_name.clone(),
            window,
            |this, state, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.preset_name = state.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));
        for (entity, color_field) in [
            (self.color_bg.clone(), true),
            (self.color_caption.clone(), false),
        ] {
            subs.push(cx.subscribe(&entity, move |this, _, event, cx| {
                if let ColorPickerEvent::Change(Some(hsla)) = event {
                    let hex = hsla_to_hex(*hsla);
                    if color_field {
                        this.job.background = hex;
                    } else {
                        this.job.caption.text_color = hex;
                    }
                    this.after_model_change(cx);
                }
            }));
        }
        for (entity, tag) in [
            (self.sel_appearance.clone(), SelectTag::Appearance),
            (self.sel_language.clone(), SelectTag::Language),
            (self.sel_caption_kind.clone(), SelectTag::CaptionKind),
            (self.sel_output_target.clone(), SelectTag::OutputTarget),
            (self.sel_image_format.clone(), SelectTag::ImageFormat),
            (self.sel_conflict.clone(), SelectTag::Conflict),
        ] {
            subs.push(
                cx.subscribe_in(&entity, window, move |this, _state, event, window, cx| {
                    if let SelectEvent::Confirm(Some(value)) = event {
                        let value = value.to_string();
                        this.on_select(tag, &value, window, cx);
                    }
                }),
            );
        }
        subs.push(cx.subscribe_in(
            &self.sel_page.clone(),
            window,
            |this, _state, event, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    let value = value.to_string();
                    this.on_select(SelectTag::PagePreset, &value, window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &self.sel_template.clone(),
            window,
            |this, _state, event, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    let value = value.to_string();
                    this.on_select(SelectTag::Template, &value, window, cx);
                }
            },
        ));
        subs.push(
            cx.subscribe(&self.slider_backdrop.clone(), |this, _, event, cx| {
                if let SliderEvent::Change(value) = event {
                    this.job.caption.backdrop_opacity =
                        value.start().round().clamp(0.0, 255.0) as u8;
                    this.after_model_change(cx);
                }
            }),
        );
        subs.push(
            cx.subscribe(&self.slider_jpeg.clone(), |this, _, event, cx| {
                if let SliderEvent::Change(value) = event {
                    this.job.output.jpeg_quality = value.start().round().clamp(1.0, 100.0) as u8;
                    cx.notify();
                }
            }),
        );
        subs.push(
            cx.subscribe(&self.slider_web_dpi.clone(), |this, _, event, cx| {
                if let SliderEvent::Change(value) = event {
                    this.job.dpi = value.start().round().clamp(72.0, 600.0) as u32;
                    this.after_model_change(cx);
                }
            }),
        );
        subs
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_theme_task(&mut self, cx: &mut Context<Self>) {
        // Move the watcher receiver into a timer task: it polls the desktop
        // preference off-thread state at 800ms, matching the old egui loop
        // without ever notifying from `render`.
        let rx = std::mem::replace(&mut self.desktop_theme_rx, std::sync::mpsc::channel().1);
        self._theme_task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(800))
                .await;
            let mut latest: Option<Option<Flavor>> = None;
            while let Ok(pref) = rx.try_recv() {
                latest = Some(pref);
            }
            if let Some(pref) = latest {
                let _ = this.update_in(cx, |this, window, cx| {
                    if this.desktop_theme != pref {
                        this.desktop_theme = pref;
                        this.apply_appearance(window, cx);
                        cx.notify();
                    }
                });
            }
        }));
    }

    fn on_num_changed(
        &mut self,
        field: NumField,
        state: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = parse_num(state, cx);
        match field {
            NumField::PageW | NumField::PageH => {
                let Some(cm) = value else { return };
                let text = format!("{cm:.2}");
                let mm = (cm * 10.0).clamp(5.0, 2000.0);
                if field == NumField::PageW {
                    self.job.page.width_mm = mm;
                } else {
                    self.job.page.height_mm = mm;
                }
                set_text(state, &text, window, cx);
            }
            NumField::Dpi => {
                let Some(v) = value else { return };
                self.job.dpi = v.round().clamp(36.0, 1200.0) as u32;
                set_text(state, &self.job.dpi.to_string(), window, cx);
                return; // DPI affects export resolution, not the preview key.
            }
            NumField::Margin | NumField::Gap => {
                let Some(cm) = value else { return };
                let mm = (cm * 10.0).clamp(0.0, 200.0);
                match &mut self.job.layout {
                    Layout::Grid {
                        margin_mm, gap_mm, ..
                    }
                    | Layout::Adaptive {
                        margin_mm, gap_mm, ..
                    } => {
                        if field == NumField::Margin {
                            *margin_mm = mm;
                        } else {
                            *gap_mm = mm;
                        }
                    }
                    Layout::Template { .. } => return,
                }
            }
            NumField::Rows | NumField::Cols => {
                let Some(v) = value else { return };
                let n = v.round().clamp(1.0, 50.0) as u32;
                match &mut self.job.layout {
                    Layout::Grid { rows, columns, .. } => {
                        if field == NumField::Rows {
                            *rows = n;
                        } else {
                            *columns = n;
                        }
                    }
                    _ => return,
                }
            }
            NumField::PhotosPerPage => {
                let Some(v) = value else { return };
                let n = v.round().clamp(1.0, 100.0) as u32;
                if let Layout::Adaptive {
                    photos_per_page, ..
                } = &mut self.job.layout
                {
                    *photos_per_page = n;
                } else {
                    return;
                }
            }
            NumField::CaptionSizeCm => {
                let Some(cm) = value else { return };
                self.job.caption.size_pt = (cm * 72.0 / 2.54).clamp(1.0, 144.0);
            }
        }
        self.after_model_change(cx);
    }

    fn on_text_changed(&mut self, field: TextField, value: String, cx: &mut Context<Self>) {
        match field {
            TextField::CaptionCustom => {
                self.job.caption.custom = value;
                self.after_model_change(cx);
            }
            TextField::FontFamily => {
                self.job.caption.font_family = value;
                cx.notify();
            }
            TextField::OutputPath => {
                // Browser downloads are a single filename, never a path.
                let value = if IS_WEB {
                    value.replace('/', "_").replace('\\', "_")
                } else {
                    value
                };
                let path = PathBuf::from(&value);
                self.job.output.path = path.clone();
                match self.job.output.target {
                    OutputTarget::Pdf | OutputTarget::Printer => self.pdf_path = path,
                    _ => self.image_dir = path,
                }
                cx.notify();
            }
            TextField::PrinterName => {
                self.job.output.printer_name = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
                cx.notify();
            }
        }
    }

    fn on_select(
        &mut self,
        tag: SelectTag,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match tag {
            SelectTag::Appearance => {
                self.appearance = match value {
                    "dark" => Appearance::Dark,
                    "light" => Appearance::Light,
                    _ => Appearance::System,
                };
                self.apply_appearance(window, cx);
                cx.notify();
            }
            SelectTag::Language => {
                if value == "system" {
                    crate::i18n::save_choice(None);
                    crate::i18n::set_locale(crate::i18n::detect_system());
                    self.language_choice = None;
                } else {
                    crate::i18n::save_choice(Some(value));
                    crate::i18n::set_locale(value);
                    self.language_choice = Some(value.to_string());
                }
                gpui_kit::component::set_locale(crate::i18n::current().bcp47);
                self.refresh_translations(window, cx);
                cx.notify();
            }
            SelectTag::PagePreset => {
                if let Some(page) = Page::from_name(value) {
                    if matches!(self.job.layout, Layout::Template { .. }) {
                        // Templates own their paper size (digiKam presets);
                        // changing preset only re-sizes width/height inputs
                        // for grid/adaptive work. Mirror egui desktop: the
                        // preset always applied. Keep template slots.
                        self.job.page = page;
                    } else {
                        let landscape = self.job.page.width_mm > self.job.page.height_mm;
                        let mut candidate = page;
                        if landscape {
                            std::mem::swap(&mut candidate.width_mm, &mut candidate.height_mm);
                        }
                        self.job.page = candidate;
                    }
                    self.sync_page_inputs(window, cx);
                    self.after_model_change(cx);
                }
            }
            SelectTag::Template => {
                if let Some(t) = self.templates.iter().find(|t| t.name == value).cloned() {
                    t.apply(&mut self.job);
                    self.rebuild_frame_uis(window, cx);
                    self.sync_all(window, cx);
                    self.preview_page = 0;
                    self.after_model_change(cx);
                }
            }
            SelectTag::CaptionKind => {
                self.job.caption.kind = match value {
                    "filename" => CaptionType::Filename,
                    "datetime" => CaptionType::DateTime,
                    "comment" => CaptionType::Comment,
                    "custom" => CaptionType::Custom,
                    _ => CaptionType::None,
                };
                self.after_model_change(cx);
            }
            SelectTag::OutputTarget => {
                let target = match value {
                    "images" => OutputTarget::Images,
                    "gimp" => OutputTarget::Gimp,
                    "printer" => OutputTarget::Printer,
                    _ => OutputTarget::Pdf,
                };
                self.set_output_target(target, window, cx);
            }
            SelectTag::ImageFormat => {
                self.job.output.image_format = match value {
                    "jpeg" => ImageFormat::Jpeg,
                    "tiff" => ImageFormat::Tiff,
                    _ => ImageFormat::Png,
                };
                cx.notify();
            }
            SelectTag::Conflict => {
                self.job.output.conflict = match value {
                    "skip" => ConflictRule::Skip,
                    "rename" => ConflictRule::Rename,
                    "error" => ConflictRule::Error,
                    _ => ConflictRule::Overwrite,
                };
                cx.notify();
            }
        }
    }

    fn set_output_target(
        &mut self,
        target: OutputTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if target == self.job.output.target {
            return;
        }
        // Preserve the last typed destination of each kind, like egui did.
        match self.job.output.target {
            OutputTarget::Pdf => self.pdf_path = self.job.output.path.clone(),
            OutputTarget::Images | OutputTarget::Gimp => {
                self.image_dir = self.job.output.path.clone()
            }
            OutputTarget::Printer => {}
        }
        self.job.output.target = target;
        self.job.output.path = match target {
            OutputTarget::Pdf => self.pdf_path.clone(),
            OutputTarget::Images | OutputTarget::Gimp => self.image_dir.clone(),
            OutputTarget::Printer => self.pdf_path.clone(),
        };
        if IS_WEB {
            self.job.output.path = PathBuf::from("print-layout.pdf");
        }
        set_text(
            &self.in_output_path,
            &self.job.output.path.to_string_lossy(),
            window,
            cx,
        );
        let value = match target {
            OutputTarget::Pdf => "pdf",
            OutputTarget::Images => "images",
            OutputTarget::Gimp => "gimp",
            OutputTarget::Printer => "printer",
        };
        let v = SharedString::from(value);
        self.sel_output_target
            .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
        cx.notify();
    }

    fn apply_appearance(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let native = native_flavor_default();
        #[cfg(not(target_arch = "wasm32"))]
        let desired = self
            .appearance
            .resolve(self.desktop_theme, native.or(self.desktop_theme));
        #[cfg(target_arch = "wasm32")]
        let desired = self.appearance.resolve(self.desktop_theme_initial, native);
        if self.applied_flavor != Some(desired) {
            self.applied_flavor = Some(desired);
            theme::apply_flavor(cx, desired);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The watcher receiver is owned by the timer task (start_theme_task);
        // this only re-applies the flavor until the first task tick lands.
        if self.applied_flavor.is_none() {
            self.apply_appearance(window, cx);
        }
    }

    /// Rebuild language-dependent retained state after a language switch:
    /// fixed select item labels and input placeholders. Strings rendered each
    /// frame (labels, titles, help text, status) update automatically.
    fn refresh_translations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Retained select labels are English captured at construction time;
        // rebuild every one in the new language (values are preserved).
        reset_labeled_select(&self.sel_language, language_items(), window, cx);
        reset_labeled_select(&self.sel_appearance, appearance_items(), window, cx);
        reset_labeled_select(&self.sel_caption_kind, caption_kind_items(), window, cx);
        reset_labeled_select(&self.sel_output_target, output_target_items(), window, cx);
        reset_labeled_select(&self.sel_image_format, image_format_items(), window, cx);
        reset_labeled_select(&self.sel_conflict, conflict_items(), window, cx);
        // The status line is a resolved string from a past event; it cannot be
        // retranslated retroactively, so fall back to the localized idle hint.
        self.status = self.idle_status();
        self.status_is_error = false;
        let mut placeholders: Vec<(Entity<InputState>, SharedString)> = vec![
            (self.in_preset_name.clone(), tr!("Preset name").into()),
            (
                self.in_printer.clone(),
                tr!("System default printer").into(),
            ),
        ];
        if !IS_WEB {
            placeholders.push((
                self.in_output_path.clone(),
                tr!("Choose a PDF filename").into(),
            ));
        }
        for ui in &self.photo_uis {
            placeholders.push((ui.caption.clone(), tr!("Optional per-photo text").into()));
        }
        for (entity, text) in placeholders {
            entity.update(cx, |state, cx| state.set_placeholder(text, window, cx));
        }
    }

    /// Localized status when there is nothing transient to report.
    fn idle_status(&self) -> String {
        if !self.job.photos.is_empty() {
            tr!("Ready").to_string()
        } else if IS_WEB {
            tr!("Import photos or drag them onto the page").to_string()
        } else {
            tr!("Add photos to build your first layout").to_string()
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status = msg.into();
        self.status_is_error = is_error;
    }

    fn after_model_change(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    // ---- photo / frame editor construction -------------------------------

    fn make_photo_ui(
        &mut self,
        id: u64,
        photo: &Photo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PhotoUi {
        let copies = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(photo.copies.to_string())
                .step(1.0)
                .min(1.0)
                .max(10000.0)
        });
        let caption = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(photo.caption_override.clone().unwrap_or_default())
                .placeholder(tr!("Optional per-photo text").to_string())
        });
        let zoom = cx.new(|_| {
            SliderState::new()
                .min(1.0)
                .max(10.0)
                .step(0.01)
                .default_value(photo.crop.zoom)
        });
        let focal_x = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(photo.crop.focal_x)
        });
        let focal_y = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(photo.crop.focal_y)
        });
        let mut subs = Vec::new();
        subs.push(
            cx.subscribe_in(&copies, window, move |this, state, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(n) = parse_num(state, cx) {
                        let n = n.round().clamp(1.0, 10000.0) as u32;
                        if let Some(ix) = this.photo_index(id) {
                            this.job.photos[ix].copies = n;
                        }
                        this.after_model_change(cx);
                    }
                }
            }),
        );
        subs.push(
            cx.subscribe_in(&caption, window, move |this, state, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    if let Some(ix) = this.photo_index(id) {
                        this.job.photos[ix].caption_override =
                            if value.is_empty() { None } else { Some(value) };
                    }
                    this.after_model_change(cx);
                }
            }),
        );
        subs.push(cx.subscribe(&zoom.clone(), move |this, _, event, cx| {
            if let SliderEvent::Change(v) = event {
                if let Some(ix) = this.photo_index(id) {
                    this.job.photos[ix].crop.zoom = v.start().clamp(1.0, 10.0);
                }
                this.after_model_change(cx);
            }
        }));
        subs.push(cx.subscribe(&focal_x.clone(), move |this, _, event, cx| {
            if let SliderEvent::Change(v) = event {
                if let Some(ix) = this.photo_index(id) {
                    this.job.photos[ix].crop.focal_x = v.start().clamp(0.0, 1.0);
                }
                this.after_model_change(cx);
            }
        }));
        subs.push(cx.subscribe(&focal_y.clone(), move |this, _, event, cx| {
            if let SliderEvent::Change(v) = event {
                if let Some(ix) = this.photo_index(id) {
                    this.job.photos[ix].crop.focal_y = v.start().clamp(0.0, 1.0);
                }
                this.after_model_change(cx);
            }
        }));
        PhotoUi {
            id,
            copies,
            caption,
            zoom,
            focal_x,
            focal_y,
            _subscriptions: subs,
        }
    }

    fn photo_index(&self, id: u64) -> Option<usize> {
        self.photo_uis.iter().position(|u| u.id == id)
    }

    fn make_frame_ui(
        &mut self,
        id: u64,
        slot: &RectMm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FrameUi {
        let mk = |window: &mut Window, cx: &mut Context<Self>, mm: f32, min: f64| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(cm_text(mm))
                    .step(0.05)
                    .min(min)
                    .max(200.0)
            })
        };
        let x = mk(window, cx, slot.x, 0.0);
        let y = mk(window, cx, slot.y, 0.0);
        let w = mk(window, cx, slot.width, 0.01);
        let h = mk(window, cx, slot.height, 0.01);
        let mut subs = Vec::new();
        for (entity, field) in [
            (x.clone(), FrameField::X),
            (y.clone(), FrameField::Y),
            (w.clone(), FrameField::W),
            (h.clone(), FrameField::H),
        ] {
            subs.push(
                cx.subscribe_in(&entity, window, move |this, state, event, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        if let Some(cm) = parse_num(state, cx) {
                            if let Some(slots) = this.template_slots_mut(id) {
                                let mm = cm * 10.0;
                                match field {
                                    FrameField::X => slots.x = mm,
                                    FrameField::Y => slots.y = mm,
                                    FrameField::W => slots.width = mm.max(0.1),
                                    FrameField::H => slots.height = mm.max(0.1),
                                }
                            }
                            this.after_model_change(cx);
                        }
                    }
                }),
            );
        }
        FrameUi {
            id,
            x,
            y,
            w,
            h,
            _subscriptions: subs,
        }
    }

    fn template_slots_mut(&mut self, frame_id: u64) -> Option<&mut RectMm> {
        let Layout::Template { slots, .. } = &mut self.job.layout else {
            return None;
        };
        let pos = self.frame_uis.iter().position(|u| u.id == frame_id)?;
        slots.get_mut(pos)
    }

    fn rebuild_frame_uis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.frame_uis.clear();
        if let Layout::Template { slots, .. } = &self.job.layout {
            let slots = slots.clone();
            for slot in &slots {
                let id = self.next_id;
                self.next_id += 1;
                let ui = self.make_frame_ui(id, slot, window, cx);
                self.frame_uis.push(ui);
            }
        }
        self.open_frames
            .retain(|id| self.frame_uis.iter().any(|u| u.id == *id));
    }

    fn rebuild_photo_uis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.photo_uis.clear();
        let photos = self.job.photos.clone();
        for photo in &photos {
            let id = self.next_id;
            self.next_id += 1;
            let ui = self.make_photo_ui(id, photo, window, cx);
            self.photo_uis.push(ui);
        }
        if self.selected_photo_id.is_none() {
            self.selected_photo_id = self.photo_uis.first().map(|u| u.id);
        }
    }

    // ---- whole-model sync (load job / template apply) ---------------------

    fn sync_page_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        set_text(
            &self.in_page_w,
            &cm_text(self.job.page.width_mm),
            window,
            cx,
        );
        set_text(
            &self.in_page_h,
            &cm_text(self.job.page.height_mm),
            window,
            cx,
        );
        let name = page_preset_name(self.job.page);
        if PAGE_PRESETS.contains(&name.as_str()) {
            let v = SharedString::from(name);
            self.sel_page
                .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
        }
    }

    fn sync_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_page_inputs(window, cx);
        set_text(&self.in_dpi, &self.job.dpi.to_string(), window, cx);
        set_text(
            &self.in_caption_custom,
            &self.job.caption.custom.clone(),
            window,
            cx,
        );
        set_text(
            &self.in_font_family,
            &self.job.caption.font_family.clone(),
            window,
            cx,
        );
        set_text(
            &self.in_caption_size,
            &format!("{:.2}", self.job.caption.size_pt * 2.54 / 72.0),
            window,
            cx,
        );
        set_text(
            &self.in_output_path,
            &self.job.output.path.to_string_lossy(),
            window,
            cx,
        );
        set_text(
            &self.in_printer,
            self.job.output.printer_name.as_deref().unwrap_or(""),
            window,
            cx,
        );
        match &self.job.layout {
            Layout::Grid {
                rows,
                columns,
                margin_mm,
                gap_mm,
            } => {
                set_text(&self.in_rows, &rows.to_string(), window, cx);
                set_text(&self.in_cols, &columns.to_string(), window, cx);
                set_text(&self.in_margin, &cm_text(*margin_mm), window, cx);
                set_text(&self.in_gap, &cm_text(*gap_mm), window, cx);
            }
            Layout::Adaptive {
                photos_per_page,
                margin_mm,
                gap_mm,
            } => {
                set_text(
                    &self.in_photos_per_page,
                    &photos_per_page.to_string(),
                    window,
                    cx,
                );
                set_text(&self.in_margin, &cm_text(*margin_mm), window, cx);
                set_text(&self.in_gap, &cm_text(*gap_mm), window, cx);
            }
            Layout::Template { name, .. } => {
                let v = SharedString::from(name.clone());
                self.sel_template
                    .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
            }
        }
        let caption_value = match self.job.caption.kind {
            CaptionType::None => "none",
            CaptionType::Filename => "filename",
            CaptionType::DateTime => "datetime",
            CaptionType::Comment => "comment",
            CaptionType::Custom => "custom",
        };
        let v = SharedString::from(caption_value);
        self.sel_caption_kind
            .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
        let target_value = match self.job.output.target {
            OutputTarget::Pdf => "pdf",
            OutputTarget::Images => "images",
            OutputTarget::Gimp => "gimp",
            OutputTarget::Printer => "printer",
        };
        let v = SharedString::from(target_value);
        self.sel_output_target
            .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
        let fmt_value = match self.job.output.image_format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpeg",
            ImageFormat::Tiff => "tiff",
        };
        let v = SharedString::from(fmt_value);
        self.sel_image_format
            .update(cx, |s, cx| s.set_selected_value(&v, window, cx));
        let conflict_value = match self.job.output.conflict {
            ConflictRule::Overwrite => "overwrite",
            ConflictRule::Skip => "skip",
            ConflictRule::Rename => "rename",
            ConflictRule::Error => "error",
        };
        let v = SharedString::from(conflict_value);
        self.sel_conflict
            .update(cx, |s, cx| s.set_selected_value(&v, window, cx));

        let opacity = self.job.caption.backdrop_opacity as f32;
        self.slider_backdrop
            .update(cx, |s, cx| s.set_value(opacity, window, cx));
        let quality = self.job.output.jpeg_quality as f32;
        self.slider_jpeg
            .update(cx, |s, cx| s.set_value(quality, window, cx));
        let dpi = (self.job.dpi as f32).clamp(72.0, 600.0);
        self.slider_web_dpi
            .update(cx, |s, cx| s.set_value(dpi, window, cx));

        let bg = hex_to_hsla(&self.job.background.clone());
        self.color_bg
            .update(cx, |s, cx| s.set_value(bg, window, cx));
        let cap = hex_to_hsla(&self.job.caption.text_color.clone());
        self.color_caption
            .update(cx, |s, cx| s.set_value(cap, window, cx));
    }

    fn load_job(&mut self, job: PrintJob, window: &mut Window, cx: &mut Context<Self>) {
        self.job = job;
        self.preview_page = 0;
        self.preview_key.clear();
        match self.job.output.target {
            OutputTarget::Pdf | OutputTarget::Printer => {
                self.pdf_path = self.job.output.path.clone()
            }
            OutputTarget::Images | OutputTarget::Gimp => {
                self.image_dir = self.job.output.path.clone()
            }
        }
        self.selected_photo_id = None;
        self.rebuild_photo_uis(window, cx);
        self.rebuild_frame_uis(window, cx);
        self.sync_all(window, cx);
        cx.notify();
    }

    // ---- presets / profiles ---------------------------------------------

    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.presets
            .upsert(&name, self.job.clone(), self.save_preset_default);
        match self.presets.save() {
            Ok(()) => {
                self.set_status(
                    if self.presets.is_default(&name) {
                        trf!("Saved preset “{name}” as the default profile", name = name)
                    } else {
                        trf!("Saved preset “{name}”", name = name)
                    },
                    false,
                );
            }
            Err(e) => self.set_status(
                trf!(
                    "Couldn't save the preset. {error}",
                    error = format!("{e:#}")
                ),
                true,
            ),
        }
        cx.notify();
    }

    fn load_preset(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = self.presets.get(name) else {
            return;
        };
        let mut job = preset.job.clone();
        let before = job.photos.len();
        job.photos
            .retain(|photo| crate::metadata::photo_is_available(&photo.path));
        let dropped = before - job.photos.len();
        self.load_job(job, window, cx);
        self.set_status(
            if dropped == 0 {
                trf!("Loaded preset “{name}”", name = name)
            } else {
                trf!(
                    "Loaded preset “{name}” · {dropped} missing photos skipped",
                    name = name,
                    dropped = dropped
                )
            },
            false,
        );
        cx.notify();
    }

    fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        self.presets.remove(name);
        match self.presets.save() {
            Ok(()) => self.set_status(trf!("Deleted preset “{name}”", name = name), false),
            Err(e) => self.set_status(
                trf!("Couldn't update presets. {error}", error = format!("{e:#}")),
                true,
            ),
        }
        cx.notify();
    }

    fn toggle_preset_default(&mut self, name: &str, cx: &mut Context<Self>) {
        self.presets.toggle_default(name);
        match self.presets.save() {
            Ok(()) => self.set_status(
                if self.presets.is_default(name) {
                    trf!("“{name}” is now the default profile", name = name)
                } else {
                    trf!("“{name}” is no longer the default profile", name = name)
                },
                false,
            ),
            Err(e) => self.set_status(
                trf!("Couldn't update presets. {error}", error = format!("{e:#}")),
                true,
            ),
        }
        cx.notify();
    }

    // ---- photos ------------------------------------------------------------

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native scan_and_add only
    fn append_photo_paths(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let first = &paths[0];
            self.recent_image_dir =
                paths::existing_dialog_directory(first, &paths::documents_dir());
        }
        let count = paths.len();
        for path in paths {
            let photo = Photo::from_path(path);
            let id = self.next_id;
            self.next_id += 1;
            let ui = self.make_photo_ui(id, &photo, window, cx);
            self.job.photos.push(photo);
            self.photo_uis.push(ui);
            if self.selected_photo_id.is_none() {
                self.selected_photo_id = Some(id);
            }
        }
        self.set_status(
            trf!(
                "Added {added} · {total} total",
                added = crate::i18n::fill(
                    trn!("{count} image", "{count} images", count as u64),
                    &[("count", count.to_string())]
                ),
                total = self.job.photos.len()
            ),
            false,
        );
        cx.notify();
    }

    // Web-only seam: called by the browser entry point (web_app.rs) through
    // the JS bridge, so a native build legitimately never uses them.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn show_error(&mut self, msg: String, cx: &mut Context<Self>) {
        self.set_status(msg, true);
        cx.notify();
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn add_web_image(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let photo = Photo::from_path(path);
        let id = self.next_id;
        self.next_id += 1;
        let ui = self.make_photo_ui(id, &photo, window, cx);
        self.job.photos.push(photo);
        self.photo_uis.push(ui);
        self.selected_photo_id = Some(id);
        self.set_status(
            crate::i18n::fill(
                trn!(
                    "{count} photograph loaded locally",
                    "{count} photographs loaded locally",
                    self.job.photos.len() as u64
                ),
                &[("count", self.job.photos.len().to_string())],
            ),
            false,
        );
        cx.notify();
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn apply_web_project(
        &mut self,
        job: PrintJob,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_job(job, window, cx);
        self.set_status(tr!("Project restored with its embedded photos"), false);
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn apply_web_templates(
        &mut self,
        xml: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match template::parse_xml(xml) {
            Ok(mut imports) => {
                let count = imports.len();
                self.templates.append(&mut imports);
                let items = template_items(&self.templates);
                self.sel_template.update(cx, |s, cx| {
                    s.set_items(SearchableVec::new(items), window, cx)
                });
                self.set_status(
                    crate::i18n::fill(
                        trn!(
                            "Imported {count} digiKam template",
                            "Imported {count} digiKam templates",
                            count as u64
                        ),
                        &[("count", count.to_string())],
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(
                trf!(
                    "Couldn't import those templates. {error}",
                    error = format!("{e:#}")
                ),
                true,
            ),
        }
        cx.notify();
    }

    fn remove_photo(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.job.photos.len() {
            return;
        }
        let removed_id = self.photo_uis[ix].id;
        let removed = self.job.photos.remove(ix);
        self.photo_uis.remove(ix);
        #[cfg(target_arch = "wasm32")]
        if !self.job.photos.iter().any(|p| p.path == removed.path) {
            crate::web_assets::remove(&removed.path);
        }
        if self.selected_photo_id == Some(removed_id) {
            self.selected_photo_id = self
                .photo_uis
                .get(ix)
                .or_else(|| self.photo_uis.last())
                .map(|u| u.id);
        }
        let _ = removed;
        cx.notify();
    }

    fn move_photo(&mut self, ix: usize, dir: i32, cx: &mut Context<Self>) {
        let jx = ix as i32 + dir;
        if jx < 0 || jx as usize >= self.job.photos.len() {
            return;
        }
        let jx = jx as usize;
        self.job.photos.swap(ix, jx);
        self.photo_uis.swap(ix, jx);
        cx.notify();
    }

    // ---- preview -----------------------------------------------------------

    fn preview_key(&self) -> String {
        serde_json::to_string(&(
            self.preview_page,
            &self.job.page,
            &self.job.layout,
            &self.job.photos,
            &self.job.auto_rotate,
            &self.job.disable_crop,
            &self.job.borderless_templates,
            &self.job.background,
            &self.job.caption,
        ))
        .unwrap_or_default()
    }

    fn maybe_queue_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Called from `render`: defer the actual (task-spawning) queueing to
        // the end of the effect cycle instead of side-effecting in render.
        if self.preview_pending || self.preview_deferred {
            return;
        }
        if self.job.page_count() == 0 {
            if self.preview_image.is_some() || !self.preview_key.is_empty() {
                self.queue_preview(window, cx);
            }
            return;
        }
        if self.preview_key() != self.preview_key {
            self.preview_deferred = true;
            cx.defer_in(window, |this, window, cx| {
                this.preview_deferred = false;
                this.queue_preview(window, cx);
            });
        }
    }

    fn queue_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview_deferred = false;
        let page_count = self.job.page_count();
        if page_count == 0 {
            self.preview_page = 0;
            self.preview_image = None;
            self.preview_pending = false;
            self.preview_key.clear();
            return;
        }
        self.preview_page = self.preview_page.min(page_count - 1);
        let key = self.preview_key();
        if key == self.preview_key {
            return;
        }
        self.preview_key = key.clone();
        if self.job.photos.is_empty() {
            self.preview_image = None;
            self.preview_pending = false;
            return;
        }
        let job = self.job.clone();
        let page = self.preview_page;
        #[cfg(not(target_arch = "wasm32"))]
        let dpi = 72;
        #[cfg(target_arch = "wasm32")]
        let dpi = 55;
        self.preview_pending = true;
        self.preview_task = Some(cx.spawn_in(window, async move |this, cx| {
            #[cfg(not(target_arch = "wasm32"))]
            let rendered = cx
                .background_spawn(async move {
                    render::render_page(&job, page, dpi).map_err(|e| format!("{e:#}"))
                })
                .await;
            #[cfg(target_arch = "wasm32")]
            let rendered = render::render_page(&job, page, dpi).map_err(|e| format!("{e:#}"));
            let _ = this.update_in(cx, |this, _window, cx| {
                this.preview_task = None;
                if this.preview_key != key {
                    return;
                }
                this.preview_pending = false;
                match rendered {
                    Ok(bitmap) => {
                        this.preview_size = bitmap.dimensions();
                        this.preview_image = Some(to_render_image(bitmap));
                    }
                    Err(e) => {
                        this.preview_image = None;
                        this.set_status(trf!("Preview unavailable. {error}", error = e), true);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    // ---- export (desktop) / download (web) ---------------------------------

    #[cfg(not(target_arch = "wasm32"))]
    fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        if self.job.output.target != OutputTarget::Printer
            && self.job.output.path.as_os_str().is_empty()
        {
            self.set_status(
                tr!("Choose an output file or folder before exporting"),
                true,
            );
            cx.notify();
            return;
        }
        if self.job.output.target == OutputTarget::Pdf {
            self.job.output.path = paths::with_pdf_extension(self.job.output.path.clone());
            self.pdf_path = self.job.output.path.clone();
            set_text(
                &self.in_output_path,
                &self.job.output.path.to_string_lossy(),
                window,
                cx,
            );
        }
        // In the Flatpak sandbox only Documents/Pictures (and portal-picked
        // files) are writable; say so plainly instead of a raw OS error.
        if std::env::var_os("FLATPAK_ID").is_some()
            && self.job.output.target != OutputTarget::Printer
        {
            let raw = &self.job.output.path;
            let absolute = if raw.is_absolute() {
                raw.clone()
            } else {
                std::env::current_dir().unwrap_or_default().join(raw)
            };
            if !paths::export_path_allowed(&absolute, &paths::sandbox_export_roots()) {
                self.set_status(
                    "That location isn't writable from the sandboxed app. Choose a folder in Documents or Pictures, or pick the destination with Browse…",
                    true,
                );
                cx.notify();
                return;
            }
        }
        if let Err(e) = self.job.validate() {
            self.set_status(
                trf!("Couldn't export. {error}", error = format!("{e:#}")),
                true,
            );
            cx.notify();
            return;
        }
        let job = self.job.clone();
        let total_pages = job.page_count();
        self.exporting = true;
        self.set_status(
            trf!(
                "Exporting… rendering page 1 of {total}",
                total = total_pages
            ),
            false,
        );
        // The export itself runs on the background executor and reports
        // pages rendered through an atomic counter; a foreground polling
        // task mirrors that into the status bar so a multi-page export
        // visibly progresses instead of looking stalled. (In debug builds
        // the render path is also optimized via [profile.dev.package].)
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<PathBuf>, String>>();
        let progress_bg = progress.clone();
        let done_bg = done.clone();
        cx.background_spawn(async move {
            let result =
                output::export_with_progress(&job, &progress_bg).map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
            done_bg.store(true, std::sync::atomic::Ordering::SeqCst);
        })
        .detach();
        self.export_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                if done.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let rendered = progress.load(std::sync::atomic::Ordering::SeqCst);
                let _ = this.update_in(cx, |this, _window, cx| {
                    if this.exporting {
                        this.set_status(
                            trf!(
                                "Exporting… {done} of {total} rendered",
                                done = rendered.min(total_pages),
                                total = crate::i18n::fill(
                                    trn!("{count} page", "{count} pages", total_pages as u64),
                                    &[("count", total_pages.to_string())]
                                )
                            ),
                            false,
                        );
                        cx.notify();
                    }
                });
            }
            // The sender stores `done` only after sending, so this never blocks.
            let result = rx
                .recv()
                .unwrap_or_else(|_| Err(tr!("export worker stopped").into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.export_task = None;
                this.exporting = false;
                match result {
                    Ok(paths) if paths.is_empty() => {
                        this.set_status(
                            tr!("Finished — sent to the printer or skipped existing output"),
                            false,
                        );
                        window.push_notification(Notification::success(tr!("Sent to printer")), cx);
                    }
                    Ok(paths) => {
                        let last = paths
                            .last()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        this.set_status(
                            trf!(
                                "Exported {files} · last: {last}",
                                files = crate::i18n::fill(
                                    trn!("{count} file", "{count} files", paths.len() as u64),
                                    &[("count", paths.len().to_string())]
                                ),
                                last = last
                            ),
                            false,
                        );
                        window.push_notification(
                            Notification::success(crate::i18n::fill(
                                trn!(
                                    "Exported {count} file",
                                    "Exported {count} files",
                                    paths.len() as u64
                                ),
                                &[("count", paths.len().to_string())],
                            )),
                            cx,
                        );
                    }
                    Err(e) => {
                        this.set_status(trf!("Export failed. {error}", error = e), true);
                        window.push_notification(
                            Notification::error(trf!("Export failed. {error}", error = e)),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(target_arch = "wasm32")]
    fn start_export(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.job.photos.is_empty() {
            self.set_status(tr!("Add at least one photo before exporting"), true);
            cx.notify();
            return;
        }
        if let Err(e) = self.job.validate() {
            self.set_status(
                trf!("Couldn't export. {error}", error = format!("{e:#}")),
                true,
            );
            cx.notify();
            return;
        }
        self.set_status(tr!("Generating PDF in this browser tab…"), false);
        match crate::web_output::pdf_bytes(&self.job) {
            Ok(bytes) => {
                let name = self
                    .job
                    .output
                    .path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("print-layout.pdf")
                    .to_owned();
                let name = if name.to_ascii_lowercase().ends_with(".pdf") {
                    name
                } else {
                    format!("{name}.pdf")
                };
                crate::web_app::download_file(&name, "application/pdf", &bytes);
                self.set_status(
                    trf!(
                        "PDF created · {pages} · {size} MiB",
                        pages = crate::i18n::fill(
                            trn!(
                                "{count} page",
                                "{count} pages",
                                self.job.page_count() as u64
                            ),
                            &[("count", self.job.page_count().to_string())]
                        ),
                        size = format!("{:.1}", bytes.len() as f64 / 1048576.0)
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(
                trf!("Export failed. {error}", error = format!("{e:#}")),
                true,
            ),
        }
        cx.notify();
    }

    #[cfg(target_arch = "wasm32")]
    fn save_project_web(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        match crate::web_output::save_project(&self.job) {
            Ok(bytes) => {
                crate::web_app::download_file(
                    "print-creator-project.json",
                    "application/json",
                    &bytes,
                );
                self.set_status(tr!("Self-contained project downloaded"), false);
            }
            Err(e) => self.set_status(
                trf!(
                    "Couldn't save the project. {error}",
                    error = format!("{e:#}")
                ),
                true,
            ),
        }
        cx.notify();
    }

    // ---- desktop file dialogs ----------------------------------------------

    #[cfg(not(target_arch = "wasm32"))]
    fn start_dialog(&mut self, kind: DialogKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_pending {
            return;
        }
        let documents = paths::documents_dir();
        let directory = match kind {
            DialogKind::AddImages | DialogKind::AddFolder => self.recent_image_dir.clone(),
            DialogKind::OutputPdf | DialogKind::OutputFolder => {
                paths::existing_dialog_directory(&self.job.output.path, &documents)
            }
            DialogKind::FontFile => self.job.caption.font_file.as_ref().map_or_else(
                || documents.clone(),
                |p| paths::existing_dialog_directory(p, &documents),
            ),
            _ => documents,
        };
        self.dialog_pending = true;
        self.set_status(tr!("Select a location in the file dialog…"), false);
        let is_new_path = matches!(
            kind,
            DialogKind::ExportTemplate | DialogKind::SaveJob | DialogKind::OutputPdf
        );
        if is_new_path {
            let suggested = match kind {
                DialogKind::ExportTemplate => "my-photo-layout.xml".to_string(),
                DialogKind::SaveJob => "print-job.json".to_string(),
                _ => self
                    .job
                    .output
                    .path
                    .file_name()
                    .map(|x| x.to_string_lossy().to_string())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "print-layout.pdf".into()),
            };
            let rx = cx.prompt_for_new_path(&directory, Some(&suggested));
            self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
                let result = rx.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.dialog_task = None;
                    this.dialog_pending = false;
                    match result {
                        Ok(Ok(Some(path))) => {
                            this.handle_dialog_selection(kind, vec![path], window, cx)
                        }
                        Ok(Ok(None)) => this.set_status(tr!("File selection canceled"), false),
                        Ok(Err(e)) => this.set_status(
                            trf!("Couldn't open the file dialog. {error}", error = e),
                            true,
                        ),
                        Err(_) => this.set_status(tr!("File dialog closed unexpectedly"), true),
                    }
                    cx.notify();
                });
            }));
        } else {
            let (files, directories, multiple, prompt) = match kind {
                DialogKind::AddImages => (true, false, true, tr!("Select photos")),
                DialogKind::AddFolder => (false, true, false, tr!("Add an image folder")),
                DialogKind::ImportTemplates => {
                    (true, false, false, tr!("Import digiKam templates"))
                }
                DialogKind::LoadJob => (true, false, false, tr!("Open print job")),
                DialogKind::FontFile => (true, false, false, tr!("Choose a caption font")),
                DialogKind::OutputFolder => (false, true, false, tr!("Choose output folder")),
                _ => unreachable!(),
            };
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files,
                directories,
                multiple,
                prompt: Some(prompt.into()),
            });
            self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
                let result = rx.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.dialog_task = None;
                    this.dialog_pending = false;
                    match result {
                        Ok(Ok(Some(paths))) if !paths.is_empty() => {
                            this.handle_dialog_selection(kind, paths, window, cx)
                        }
                        Ok(Ok(_)) => this.set_status(tr!("File selection canceled"), false),
                        Ok(Err(e)) => this.set_status(
                            trf!("Couldn't open the file dialog. {error}", error = e),
                            true,
                        ),
                        Err(_) => this.set_status(tr!("File dialog closed unexpectedly"), true),
                    }
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn handle_dialog_selection(
        &mut self,
        kind: DialogKind,
        selections: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = selections.first().cloned() else {
            self.set_status(tr!("File selection canceled"), false);
            return;
        };
        match kind {
            DialogKind::AddImages | DialogKind::AddFolder => {
                self.recent_image_dir =
                    paths::existing_dialog_directory(&path, &paths::documents_dir());
                self.scan_and_add(selections, window, cx);
            }
            DialogKind::ImportTemplates => match template::load_xml(&path) {
                Ok(new) => {
                    let count = new.len();
                    self.templates.extend(new);
                    let items = template_items(&self.templates);
                    self.sel_template.update(cx, |s, cx| {
                        s.set_items(SearchableVec::new(items), window, cx)
                    });
                    self.set_status(
                        crate::i18n::fill(
                            trn!(
                                "Imported {count} digiKam layout",
                                "Imported {count} digiKam layouts",
                                count as u64
                            ),
                            &[("count", count.to_string())],
                        ),
                        false,
                    );
                }
                Err(e) => self.set_status(
                    trf!(
                        "Couldn't import those templates. {error}",
                        error = format!("{e:#}")
                    ),
                    true,
                ),
            },
            DialogKind::ExportTemplate => {
                match template::write_compatible_template(&self.job, tr!("My Photo Layout"), &path)
                {
                    Ok(()) => self.set_status(
                        trf!("Saved template · {path}", path = path.display()),
                        false,
                    ),
                    Err(e) => self.set_status(
                        trf!(
                            "Couldn't save the template. {error}",
                            error = format!("{e:#}")
                        ),
                        true,
                    ),
                }
            }
            DialogKind::SaveJob => {
                let write = serde_json::to_string_pretty(&self.job)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| std::fs::write(&path, text).map_err(anyhow::Error::from));
                match write {
                    Ok(()) => self.set_status(trf!("Saved · {path}", path = path.display()), false),
                    Err(e) => self.set_status(
                        trf!("Couldn't save the job. {error}", error = format!("{e:#}")),
                        true,
                    ),
                }
            }
            DialogKind::LoadJob => {
                let loaded = std::fs::read_to_string(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| {
                        serde_json::from_str::<PrintJob>(&text).map_err(anyhow::Error::from)
                    });
                match loaded {
                    Ok(job) => {
                        self.load_job(job, window, cx);
                        self.set_status(trf!("Loaded · {path}", path = path.display()), false);
                    }
                    Err(e) => {
                        self.set_status(trf!("Couldn't load that job. Check it's a Print Creator JSON file, then try again. ({error})", error = format!("{e:#}")), true)
                    }
                }
            }
            DialogKind::FontFile => {
                self.job.caption.font_file = Some(path);
                self.set_status(tr!("Caption font selected"), false);
                self.after_model_change(cx);
            }
            DialogKind::OutputPdf => {
                if self.job.output.target == OutputTarget::Pdf {
                    self.job.output.path = paths::with_pdf_extension(path);
                    self.pdf_path = self.job.output.path.clone();
                    set_text(
                        &self.in_output_path,
                        &self.job.output.path.to_string_lossy(),
                        window,
                        cx,
                    );
                    self.set_status(
                        trf!(
                            "PDF destination · {path}",
                            path = self.job.output.path.display()
                        ),
                        false,
                    );
                }
            }
            DialogKind::OutputFolder => {
                if matches!(
                    self.job.output.target,
                    OutputTarget::Images | OutputTarget::Gimp
                ) {
                    self.job.output.path = path;
                    self.image_dir = self.job.output.path.clone();
                    set_text(
                        &self.in_output_path,
                        &self.job.output.path.to_string_lossy(),
                        window,
                        cx,
                    );
                    self.set_status(
                        trf!(
                            "Output folder · {path}",
                            path = self.job.output.path.display()
                        ),
                        false,
                    );
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn scan_and_add(
        &mut self,
        selections: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.importing = true;
        self.set_status(tr!("Scanning images…"), false);
        self.import_task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move { crate::collect_images(&selections) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.import_task = None;
                this.importing = false;
                if found.is_empty() {
                    this.set_status(
                        tr!("No supported image files found in that selection"),
                        true,
                    );
                } else {
                    this.append_photo_paths(found, window, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    // ---- action handlers -----------------------------------------------------

    fn on_action_export(&mut self, _: &ExportPrint, window: &mut Window, cx: &mut Context<Self>) {
        self.start_export(window, cx);
    }
    fn on_action_add_photos(&mut self, _: &AddPhotos, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_photos(window, cx);
    }
    fn on_action_add_folder(&mut self, _: &AddFolder, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_folder(window, cx);
    }
    fn on_action_import_templates(
        &mut self,
        _: &ImportTemplates,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_templates(window, cx);
    }
    fn on_action_load_job(&mut self, _: &LoadJob, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_load_job(window, cx);
    }
    fn on_action_save_job(&mut self, _: &SaveJobFile, window: &mut Window, cx: &mut Context<Self>) {
        self.save_job(window, cx);
    }
    fn on_action_save_template(
        &mut self,
        _: &SaveTemplateXml,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_template(window, cx);
    }

    fn pick_photos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::AddImages, window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = cx;
            let _ = window;
            crate::web_app::open_photos();
        }
    }
    fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::AddFolder, window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (window, cx);
            crate::web_app::open_photos();
        }
    }
    fn pick_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::ImportTemplates, window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (window, cx);
            crate::web_app::open_templates();
        }
    }
    fn pick_load_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::LoadJob, window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (window, cx);
            crate::web_app::open_project();
        }
    }
    fn save_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::SaveJob, window, cx);
        #[cfg(target_arch = "wasm32")]
        self.save_project_web(window, cx);
    }
    fn save_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.start_dialog(DialogKind::ExportTemplate, window, cx);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (window, cx);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn copy_cli_command(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        match crate::cli_export::shell_command(&self.job) {
            Ok(cmd) => {
                cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                self.set_status(tr!("CLI command copied to the clipboard"), false);
            }
            Err(e) => self.set_status(
                trf!(
                    "Couldn't copy the CLI command. {error}",
                    error = format!("{e:#}")
                ),
                true,
            ),
        }
        cx.notify();
    }

    fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.open_dialog(cx, |dialog, _window, cx| {
            let muted = cx.theme().muted_foreground;
            dialog
                .title(tr!("About Print Creator"))
                .child(
                    v_flex()
                        .gap_2()
                        .items_start()
                        .child(div().text_lg().font_semibold().child(crate::APP_NAME))
                        .child(trf!(
                            "Version {version}",
                            version = env!("CARGO_PKG_VERSION")
                        ))
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    img(AUTHOR_AVATAR_KEY)
                                        .id("author-avatar")
                                        .size(px(20.0))
                                        .rounded_full(),
                                )
                                .child(trf!(
                                    "Author: {author}",
                                    author = env!("CARGO_PKG_AUTHORS")
                                )),
                        )
                        .child(trf!(
                            "License: {license}",
                            license = env!("CARGO_PKG_LICENSE")
                        ))
                        .child(
                            div().text_sm().text_color(muted).child(tr!(
                                "Photo print layouts with digiKam-compatible templates"
                            )),
                        ),
                )
                .footer(
                    Button::new("about-ok")
                        .primary()
                        .label("Done")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
        });
    }
}

fn native_flavor_default() -> Option<Flavor> {
    None
}

fn to_render_image(mut image: image::RgbaImage) -> Arc<RenderImage> {
    // GPUI's renderer consumed frames are BGRA-ordered (its decoder swaps
    // channels); mirror that conversion so preview colors stay true.
    for pixel in image.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

// ---------------------------------------------------------------------------
// Pure preview geometry (ported from the egui overlay, unit-tested below).
// ---------------------------------------------------------------------------

fn preview_mm_rect(page: Page, paper: Bounds<Pixels>, rect: RectMm) -> Bounds<Pixels> {
    bnd(
        point(
            paper.left() + px(rect.x / page.width_mm * paper.size.width.to_f64() as f32),
            paper.top() + px(rect.y / page.height_mm * paper.size.height.to_f64() as f32),
        ),
        size(
            px(rect.width / page.width_mm * paper.size.width.to_f64() as f32),
            px(rect.height / page.height_mm * paper.size.height.to_f64() as f32),
        ),
    )
}

fn preview_layout_area(page: Page, layout: &Layout) -> Option<RectMm> {
    match layout {
        Layout::Grid { margin_mm, .. } => Some(RectMm {
            x: *margin_mm,
            y: *margin_mm,
            width: (page.width_mm - 2.0 * margin_mm).max(0.0),
            height: (page.height_mm - 2.0 * margin_mm).max(0.0),
        }),
        Layout::Adaptive { margin_mm, .. } => Some(RectMm {
            x: *margin_mm,
            y: *margin_mm,
            width: (page.width_mm - 2.0 * margin_mm).max(0.0),
            height: (page.height_mm - 2.0 * margin_mm).max(0.0),
        }),
        Layout::Template { .. } => None,
    }
}

fn contain_rect(bounds: Bounds<Pixels>, image_size: (u32, u32)) -> Bounds<Pixels> {
    let (iw, ih) = (image_size.0.max(1) as f32, image_size.1.max(1) as f32);
    let scale =
        (bounds.size.width.to_f64() as f32 / iw).min(bounds.size.height.to_f64() as f32 / ih);
    let w = iw * scale;
    let h = ih * scale;
    bnd(
        point(
            bounds.left() + px((bounds.size.width.to_f64() as f32 - w) / 2.0),
            bounds.top() + px((bounds.size.height.to_f64() as f32 - h) / 2.0),
        ),
        size(px(w), px(h)),
    )
}

#[cfg(test)]
mod preview_guide_tests {
    // Scoped imports only: a glob would pull GPUI's `#[gpui::test]` macro
    // into scope and shadow the builtin `#[test]` attribute.
    use super::{bnd, preview_layout_area, preview_mm_rect};
    use crate::model::{Layout, Page, PrintJob, RectMm};
    use gpui_kit::{point, px, size, ExternalPaths};
    use std::path::PathBuf;

    #[test]
    fn a4_page_and_grid_area_have_correct_physical_proportions() {
        let job = PrintJob::default();
        let paper = bnd(point(px(10.0), px(20.0)), size(px(210.0), px(297.0)));
        let outer = preview_mm_rect(
            job.page,
            paper,
            RectMm {
                x: 0.0,
                y: 0.0,
                width: job.page.width_mm,
                height: job.page.height_mm,
            },
        );
        assert_eq!(outer, paper);
        // Default grid margin is 7mm: area insets by 7/210 of the width.
        let area = preview_layout_area(job.page, &job.layout).unwrap();
        assert_eq!((area.width, area.height), (196.0, 283.0));
        let drawn = preview_mm_rect(job.page, paper, area);
        assert!((drawn.left().to_f64() as f32 - 17.0).abs() < 0.001);
        assert!((drawn.top().to_f64() as f32 - 27.0).abs() < 0.001);
        assert!((drawn.size.width.to_f64() as f32 - 196.0).abs() < 0.001);
        assert!((drawn.size.height.to_f64() as f32 - 283.0).abs() < 0.001);
    }

    #[test]
    fn template_uses_individual_frames_instead_of_a_global_margin() {
        let page = Page::from_name("a4").unwrap();
        let layout = Layout::Template {
            name: "custom".into(),
            slots: vec![RectMm {
                x: 10.0,
                y: 20.0,
                width: 35.0,
                height: 40.0,
            }],
            auto_rotate: false,
        };
        let paper = bnd(point(px(0.0), px(0.0)), size(px(420.0), px(594.0)));
        assert!(preview_layout_area(page, &layout).is_none());
        let slot = match &layout {
            Layout::Template { slots, .. } => slots[0],
            _ => unreachable!(),
        };
        let rect = preview_mm_rect(page, paper, slot);
        assert_eq!(
            (
                rect.left().to_f64() as f32,
                rect.top().to_f64() as f32,
                rect.size.width.to_f64() as f32,
                rect.size.height.to_f64() as f32
            ),
            (20.0, 40.0, 70.0, 80.0)
        );
    }

    #[test]
    fn dropped_paths_keep_local_order() {
        let dropped =
            ExternalPaths([PathBuf::from("/tmp/a.jpg"), PathBuf::from("/tmp/folder")].into());
        assert_eq!(
            dropped.paths(),
            &[PathBuf::from("/tmp/a.jpg"), PathBuf::from("/tmp/folder")]
        );
    }
}

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-e", ExportPrint, Some("PrintCreator")),
        KeyBinding::new("ctrl-o", AddPhotos, Some("PrintCreator")),
        KeyBinding::new("ctrl-s", SaveJobFile, Some("PrintCreator")),
    ]);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn launch() -> anyhow::Result<()> {
    // GPUI's native Wayland backend receives file drops directly, so the old
    // XWayland workaround (needed by winit/egui) is gone: no env mutation.
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bnd(
            point(px(80.0), px(60.0)),
            size(px(1330.0), px(850.0)),
        ))),
        window_min_size: Some(size(px(950.0), px(600.0))),
        ..Default::default()
    };
    gpui_kit::application()
        .with_assets(AppAssets::new(""))
        .run(|cx| {
            gpui_kit::init(cx);
            theme::apply_flavor(cx, Flavor::Mocha);
            cx.set_app_identity(crate::APP_ID, crate::APP_NAME);
            bind_keys(cx);
            cx.on_window_closed(|cx, _id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title(crate::APP_NAME);
                let view = cx.new(|cx| PrintCreatorView::new(window, cx));
                // Dev-only (driver feature): preload a job file so screenshots
                // and driver sessions can start from a populated document.
                #[cfg(feature = "driver")]
                if let Ok(job_path) = std::env::var("PRINT_CREATOR_DEV_JOB") {
                    if let Ok(text) = std::fs::read_to_string(&job_path) {
                        if let Ok(job) = serde_json::from_str::<PrintJob>(&text) {
                            view.update(cx, |this, cx| {
                                this.load_job(job, window, cx);
                            });
                        }
                    }
                }
                view
            })
            .detach_and_log_err(cx);
        });
    Ok(())
}

// ---------------------------------------------------------------------------
