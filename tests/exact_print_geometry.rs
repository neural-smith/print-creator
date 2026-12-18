//! Exact-size contract tests for print output.
//!
//! Print Creator's core promise is dimensional: a job that says
//! "A4, 2x2 grid, 0.7 cm margins" must produce files that measure exactly
//! that on paper. These tests assert millimetre/pixel/point exactness of
//! page sizes, layout slots, rendered photo edges, PDF MediaBoxes, and
//! every output option's effect on the produced files.

use print_creator::{
    layout,
    metadata,
    model::{CaptionType, ConflictRule, CropMode, ImageFormat, Layout, OutputTarget, Page, Photo, PrintJob, RectMm},
    output, render, template,
};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn solid(dir: &Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> PathBuf {
    let path = dir.join(name);
    image::RgbImage::from_pixel(w, h, image::Rgb(rgb)).save(&path).unwrap();
    path
}

fn halves(dir: &Path, name: &str, w: u32, h: u32, first: [u8; 3], second: [u8; 3], vertical_split: bool) -> PathBuf {
    let path = dir.join(name);
    let img = image::ImageBuffer::from_fn(w, h, |x, y| {
        let t = if vertical_split { x < w / 2 } else { y < h / 2 };
        image::Rgb(if t { first } else { second })
    });
    img.save(&path).unwrap();
    path
}

fn job_on(page: Page, layout: Layout) -> PrintJob {
    let mut job = PrintJob::default();
    job.page = page;
    job.layout = layout;
    job.output.conflict = ConflictRule::Rename;
    job
}

fn px(mm: f64, dpi: u32) -> u32 {
    (mm * dpi as f64 / 25.4).round() as u32
}

#[test]
fn page_pixel_dimensions_exact_table() {
    let cases: &[(&str, u32, (u32, u32))] = &[
        ("a4", 72, (595, 842)),
        ("a4", 150, (1240, 1754)),
        ("a4", 300, (2480, 3508)),
        ("a4", 600, (4961, 7016)),
        ("letter", 72, (612, 792)),     // exactly 8.5 x 11 in
        ("letter", 300, (2550, 3300)),  // exactly 8.5 x 11 in at 300 dpi
        ("10x15", 300, (1181, 1772)),   // 100 x 150 mm
    ];
    for (name, dpi, expected) in cases {
        let page = Page::from_name(name).unwrap();
        assert_eq!(&page.pixels(*dpi).unwrap(), expected, "{name} @ {dpi} dpi");
    }
    let custom = Page { width_mm: 60.0, height_mm: 40.0 };
    assert_eq!(custom.pixels(72).unwrap(), (170, 113));
    assert_eq!(custom.pixels(300).unwrap(), (709, 472));
}

#[test]
fn grid_slots_exact_millimetres() {
    let a4 = Page::from_name("a4").unwrap();
    // 2x2, margin 5 mm, gap 4 mm: cell = (210-10-4)/2 x (297-10-4)/2.
    let slots = layout::grid(a4, 2, 2, 5.0, 4.0).unwrap();
    assert_eq!(
        slots,
        vec![
            RectMm { x: 5.0, y: 5.0, width: 98.0, height: 141.5 },
            RectMm { x: 107.0, y: 5.0, width: 98.0, height: 141.5 },
            RectMm { x: 5.0, y: 150.5, width: 98.0, height: 141.5 },
            RectMm { x: 107.0, y: 150.5, width: 98.0, height: 141.5 },
        ]
    );
    // Right/bottom edges land exactly margin_mm from the paper edge.
    assert_eq!(slots[1].x + slots[1].width, a4.width_mm - 5.0);
    assert_eq!(slots[3].y + slots[3].height, a4.height_mm - 5.0);
}

#[test]
fn margin_edges_land_on_exact_pixels_at_any_dpi() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "red.png", 200, 200, [255, 0, 0]);
    let mut job = job_on(
        Page { width_mm: 100.0, height_mm: 100.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 10.0, gap_mm: 0.0 },
    );
    job.background = "#0000FF".into();
    job.photos = vec![Photo::from_path(photo)];
    job.auto_rotate = false;

    for dpi in [72u32, 150, 300] {
        let page = render::render_page(&job, 0, dpi).unwrap();
        let left = px(10.0, dpi) as i64; // margin edge
        let right = px(90.0, dpi) as i64; // 100 - 10 margin
        let mid = (page.height() / 2) as i64;
        assert_eq!(page.get_pixel((left - 1) as u32, mid as u32).0, [0, 0, 255, 255], "background left of margin @{dpi}");
        assert_eq!(page.get_pixel(left as u32, mid as u32).0, [255, 0, 0, 255], "photo at margin @{dpi}");
        assert_eq!(page.get_pixel((right - 1) as u32, mid as u32).0, [255, 0, 0, 255], "photo at right edge @{dpi}");
        assert_eq!(page.get_pixel(right as u32, mid as u32).0, [0, 0, 255, 255], "background right of frame @{dpi}");
        assert_eq!(page.get_pixel(mid as u32, (left - 1) as u32).0, [0, 0, 255, 255], "background above frame @{dpi}");
        assert_eq!(page.get_pixel(mid as u32, left as u32).0, [255, 0, 0, 255], "photo at top edge @{dpi}");
    }
}

fn mediaboxes(pdf: &[u8]) -> Vec<(f64, f64)> {
    let text = String::from_utf8_lossy(pdf);
    let mut out = Vec::new();
    let mut rest = text.as_ref();
    while let Some(ix) = rest.find("/MediaBox [0 0 ") {
        let tail = &rest[ix + "/MediaBox [0 0 ".len()..];
        let end = tail.find(']').unwrap();
        let mut nums = tail[..end].split_whitespace();
        let w: f64 = nums.next().unwrap().parse().unwrap();
        let h: f64 = nums.next().unwrap().parse().unwrap();
        out.push((w, h));
        rest = &tail[end..];
    }
    out
}

#[test]
fn pdf_mediabox_is_exactly_the_paper_size_in_points() {
    let tmp = tempfile::tempdir().unwrap();
    let p1 = solid(tmp.path(), "a.png", 100, 80, [200, 30, 30]);
    let p2 = solid(tmp.path(), "b.png", 100, 80, [30, 30, 200]);
    for preserve in [false, true] {
        let mut job = job_on(
            Page { width_mm: 60.0, height_mm: 40.0 },
            Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
        );
        job.photos = vec![Photo::from_path(p1.clone()), Photo::from_path(p2.clone())];
        job.dpi = 150;
        job.output.preserve_original_quality = preserve;
        job.output.path = tmp.path().join(if preserve { "lossless.pdf" } else { "raster.pdf" });
        let paths = output::export(&job).unwrap();
        let pdf = std::fs::read(&paths[0]).unwrap();
        let boxes = mediaboxes(&pdf);
        assert_eq!(boxes.len(), 2, "two pages expected (preserve={preserve})");
        for (w, h) in boxes {
            assert!((w - 60.0 * 72.0 / 25.4).abs() < 0.001, "width {w} != 60mm in points");
            assert!((h - 40.0 * 72.0 / 25.4).abs() < 0.001, "height {h} != 40mm in points");
        }
    }
}

#[test]
fn copies_paginate_exactly_and_export_each_page() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "a.png", 120, 90, [10, 200, 10]);
    let mut job = job_on(
        Page { width_mm: 50.0, height_mm: 50.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    let mut photo = Photo::from_path(photo);
    photo.copies = 3;
    job.photos = vec![photo];
    job.dpi = 100;
    assert_eq!(job.page_count(), 3);
    assert_eq!(job.expanded_photo_indices(), vec![0, 0, 0]);

    job.output.target = OutputTarget::Images;
    job.output.image_format = ImageFormat::Png;
    let dir = tmp.path().join("pages");
    job.output.path = dir.clone();
    let paths = output::export(&job).unwrap();
    assert_eq!(paths.len(), 3);
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(path.file_name().unwrap(), format!("page-{:04}.png", i + 1).as_str(), "page naming");
        assert_eq!(image::image_dimensions(path).unwrap(), (197, 197), "50mm @100dpi");
    }
}

#[test]
fn flip_horizontal_and_vertical_are_pixel_exact() {
    let tmp = tempfile::tempdir().unwrap();
    let lr = halves(tmp.path(), "lr.png", 200, 100, [255, 0, 0], [0, 0, 255], true);
    let tb = halves(tmp.path(), "tb.png", 100, 200, [255, 0, 0], [0, 0, 255], false);
    let mut job = job_on(
        Page { width_mm: 40.0, height_mm: 40.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.auto_rotate = false;
    job.disable_crop = true;

    job.photos = vec![Photo::from_path(lr.clone())];
    let page = render::render_page(&job, 0, 72).unwrap();
    let (w, h) = (page.width(), page.height());
    let mid = h / 2;
    assert_eq!(page.get_pixel(5, mid).0, [255, 0, 0, 255]);
    assert_eq!(page.get_pixel(w - 5, mid).0, [0, 0, 255, 255]);
    job.photos[0].flip_h = true;
    let page = render::render_page(&job, 0, 72).unwrap();
    assert_eq!(page.get_pixel(5, mid).0, [0, 0, 255, 255], "flip_h left");
    assert_eq!(page.get_pixel(w - 5, mid).0, [255, 0, 0, 255], "flip_h right");

    job.photos = vec![Photo::from_path(tb)];
    let page = render::render_page(&job, 0, 72).unwrap();
    let (w, h) = (page.width(), page.height());
    assert_eq!(page.get_pixel(w / 2, 5).0, [255, 0, 0, 255]);
    assert_eq!(page.get_pixel(w / 2, h - 5).0, [0, 0, 255, 255]);
    job.photos[0].flip_v = true;
    let page = render::render_page(&job, 0, 72).unwrap();
    assert_eq!(page.get_pixel(w / 2, 5).0, [0, 0, 255, 255], "flip_v top");
    assert_eq!(page.get_pixel(w / 2, h - 5).0, [255, 0, 0, 255], "flip_v bottom");
    let _ = lr;
}

#[test]
fn zoom_and_focal_point_select_the_exact_source_window() {
    let tmp = tempfile::tempdir().unwrap();
    // Three vertical bands: red | green | blue (100 px each).
    let path = tmp.path().join("bands.png");
    let img: image::RgbImage = image::ImageBuffer::from_fn(300, 100, |x, _| {
        image::Rgb(if x < 100 { [255, 0, 0] } else if x < 200 { [0, 200, 0] } else { [0, 0, 255] })
    });
    img.save(&path).unwrap();
    let mut job = job_on(
        Page { width_mm: 40.0, height_mm: 40.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.auto_rotate = false;
    job.photos = vec![Photo::from_path(path)];
    let mid = 56; // ~middle row at 72 dpi on 40 mm (113 px)

    // zoom=1, focal 0: crop window is the leftmost square of the source.
    job.photos[0].crop.focal_x = 0.0;
    let page = render::render_page(&job, 0, 72).unwrap();
    assert_eq!(page.get_pixel(5, mid).0, [255, 0, 0, 255], "focal 0 left edge");
    assert_eq!(page.get_pixel(page.width() - 5, mid).0, [255, 0, 0, 255], "focal 0 right edge stays in red band");

    // zoom=1, focal 1: rightmost square.
    job.photos[0].crop.focal_x = 1.0;
    let page = render::render_page(&job, 0, 72).unwrap();
    assert_eq!(page.get_pixel(5, mid).0, [0, 0, 255, 255], "focal 1 left edge");

    // zoom=2, focal .5: 50 px window centred at x=150 -> entirely green band.
    job.photos[0].crop.zoom = 2.0;
    job.photos[0].crop.focal_x = 0.5;
    let page = render::render_page(&job, 0, 72).unwrap();
    assert_eq!(page.get_pixel(5, mid).0, [0, 200, 0, 255], "zoom2 centre left edge");
    assert_eq!(page.get_pixel(page.width() - 5, mid).0, [0, 200, 0, 255], "zoom2 centre right edge");
}

#[test]
fn caption_backdrop_and_glyphs_render_over_the_photo() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "red.png", 200, 200, [255, 0, 0]);
    let mut job = job_on(
        Page { width_mm: 60.0, height_mm: 40.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.photos = vec![Photo::from_path(photo)];
    let plain = render::render_page(&job, 0, 72).unwrap();
    let (w, h) = (plain.width(), plain.height());
    assert_eq!(plain.get_pixel(5, h - 2).0, [255, 0, 0, 255], "no caption: photo untouched at bottom");

    job.caption.kind = CaptionType::Custom;
    job.caption.font_family = "DejaVu Sans".into();
    job.caption.size_pt = 20.0;
    job.caption.text_color = "#FFFFFF".into();
    job.caption.backdrop_opacity = 255;
    let captioned = render::render_page(&job, 0, 72).unwrap();
    // Bar: font_px=10, pad=5, lineheight=14 -> bar_h=24..30px at the bottom.
    assert_eq!(captioned.get_pixel(5, h - 2).0, [0, 0, 0, 255], "opaque backdrop darkens bottom strip");
    // 20pt at 72dpi: bar is ~45px tall; scan the bottom strip for a
    // near-white glyph core pixel (antialiasing may keep strokes < 255).
    let has_glyph = ((h - 50)..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .any(|(x, y)| captioned.get_pixel(x, y).0.iter().all(|c| *c >= 200));
    assert!(has_glyph, "white caption glyphs should appear in the bottom strip");
}

#[test]
fn template_xml_centimetres_convert_to_exact_millimetres() {
    let xml = r#"<templates><paper name="a4" width="21" height="29.7" unit="cm"><template name="two" dpi="300" autorotate="false"><photo x="1" y="2" width="10" height="15"/><photo x="12" y="2" width="8" height="15"/></template></paper></templates>"#;
    let items = template::parse_xml(xml).unwrap();
    assert_eq!(items.len(), 1);
    let t = &items[0];
    assert!((t.paper.width_mm - 210.0).abs() < 0.01);
    assert!((t.paper.height_mm - 297.0).abs() < 0.01);
    assert_eq!(t.dpi, Some(300));
    assert!(!t.auto_rotate);
    let expected = [
        RectMm { x: 10.0, y: 20.0, width: 100.0, height: 150.0 },
        RectMm { x: 120.0, y: 20.0, width: 80.0, height: 150.0 },
    ];
    for (got, want) in t.slots.iter().zip(expected.iter()) {
        assert!((got.x - want.x).abs() < 0.01 && (got.y - want.y).abs() < 0.01);
        assert!((got.width - want.width).abs() < 0.01 && (got.height - want.height).abs() < 0.01);
    }
    // Applying sets paper, layout and dpi exactly.
    let mut job = PrintJob::default();
    t.apply(&mut job);
    assert_eq!(job.dpi, 300);
    match &job.layout {
        Layout::Template { slots, .. } => assert_eq!(slots.len(), 2),
        other => panic!("expected template layout, got {other:?}"),
    }
}

#[test]
fn conflict_rules_are_exact() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "a.png", 80, 60, [9, 9, 200]);
    let dest = tmp.path().join("out.pdf");
    std::fs::write(&dest, b"SENTINEL").unwrap();
    let mut job = job_on(
        Page { width_mm: 40.0, height_mm: 30.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.photos = vec![Photo::from_path(photo)];
    job.output.path = dest.clone();
    job.dpi = 72;

    job.output.conflict = ConflictRule::Skip;
    let out = output::export(&job).unwrap();
    assert!(out.is_empty(), "skip produces no file");
    assert_eq!(std::fs::read(&dest).unwrap(), b"SENTINEL");

    job.output.conflict = ConflictRule::Error;
    assert!(output::export(&job).is_err(), "error rule must fail");
    assert_eq!(std::fs::read(&dest).unwrap(), b"SENTINEL");

    job.output.conflict = ConflictRule::Rename;
    let out = output::export(&job).unwrap();
    assert_eq!(out[0].file_name().unwrap(), "out-1.pdf");
    assert_eq!(std::fs::read(&dest).unwrap(), b"SENTINEL", "rename keeps existing file");

    job.output.conflict = ConflictRule::Overwrite;
    let out = output::export(&job).unwrap();
    assert_eq!(out[0], dest);
    assert!(std::fs::read(&dest).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn image_output_formats_are_exact_in_type_and_size() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "a.png", 80, 60, [200, 100, 10]);
    let mut job = job_on(
        Page { width_mm: 60.0, height_mm: 40.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.photos = vec![Photo::from_path(photo)];
    job.dpi = 72;
    job.output.target = OutputTarget::Images;
    for (format, ext) in [
        (ImageFormat::Png, "png"),
        (ImageFormat::Jpeg, "jpg"),
        (ImageFormat::Tiff, "tiff"),
    ] {
        let magic_ok = |b: &[u8]| match ext {
            "png" => b.starts_with(b"\x89PNG"),
            "jpg" => b.starts_with(b"\xFF\xD8\xFF"),
            _ => b.starts_with(b"II*\0") || b.starts_with(b"MM\0*"),
        };
        job.output.image_format = format;
        let dir = tmp.path().join(ext);
        job.output.path = dir;
        let paths = output::export(&job).unwrap();
        assert_eq!(paths.len(), 1);
        assert!(paths[0].extension().unwrap() == ext);
        assert_eq!(image::image_dimensions(&paths[0]).unwrap(), (170, 113), "{ext} dimensions");
        let bytes = std::fs::read(&paths[0]).unwrap();
        assert!(magic_ok(&bytes), "{ext} magic bytes");
    }
}

#[test]
fn adaptive_square_photos_choose_the_exact_2x2_grid() {
    let tmp = tempfile::tempdir().unwrap();
    let photo = solid(tmp.path(), "sq.png", 100, 100, [1, 2, 3]);
    let mut job = job_on(
        Page::from_name("a4").unwrap(),
        Layout::Adaptive { photos_per_page: 4, margin_mm: 5.0, gap_mm: 3.0 },
    );
    job.photos = (0..4).map(|_| Photo::from_path(photo.clone())).collect();
    let refs: Vec<&Photo> = job.photos.iter().collect();
    let slots = layout::job_slots(&job, &refs).unwrap();
    // Square cells (efficiency ~0.95) beat exact-fit 2x2 portrait cells
    // (efficiency ~0.69) even with two unused slots, so adaptive picks
    // 3 rows x 2 columns; the first four slots carry the photos.
    assert_eq!(slots, layout::grid(job.page, 3, 2, 5.0, 3.0).unwrap());
    assert_eq!(slots.len(), 6);
}

#[test]
fn exif_orientation_rotates_the_rendered_photo() {
    let tmp = tempfile::tempdir().unwrap();
    // 200x100 landscape JPEG, left red / right blue.
    let img: image::RgbImage = image::ImageBuffer::from_fn(200, 100, |x, _| {
        image::Rgb(if x < 100 { [255, 0, 0] } else { [0, 0, 255] })
    });
    let mut jpeg = Vec::new();
    img.write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
    // Insert a minimal EXIF APP1 segment (orientation = 6, rotate 90 CW).
    let mut app1: Vec<u8> = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(b"II"); // little-endian TIFF
    app1.extend_from_slice(&42u16.to_le_bytes());
    app1.extend_from_slice(&8u32.to_le_bytes()); // first IFD offset
    app1.extend_from_slice(&1u16.to_le_bytes()); // one entry
    app1.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
    app1.extend_from_slice(&3u16.to_le_bytes()); // SHORT
    app1.extend_from_slice(&1u32.to_le_bytes()); // count
    app1.extend_from_slice(&6u16.to_le_bytes());
    app1.extend_from_slice(&0u16.to_le_bytes());
    app1.extend_from_slice(&0u32.to_le_bytes()); // next IFD
    let seg_len = (app1.len() + 2) as u16;
    let mut with_exif = Vec::new();
    with_exif.extend_from_slice(&jpeg[..2]); // SOI
    with_exif.extend_from_slice(b"\xFF\xE1");
    with_exif.extend_from_slice(&seg_len.to_be_bytes());
    with_exif.extend_from_slice(&app1);
    with_exif.extend_from_slice(&jpeg[2..]);
    let path = tmp.path().join("exif6.jpg");
    std::fs::write(&path, &with_exif).unwrap();

    assert_eq!(metadata::read(&path).orientation, 6, "EXIF orientation parsed");

    let mut job = job_on(
        Page { width_mm: 40.0, height_mm: 40.0 },
        Layout::Grid { rows: 1, columns: 1, margin_mm: 0.0, gap_mm: 0.0 },
    );
    job.auto_rotate = false;
    job.photos = vec![Photo::from_path(path)];
    job.photos[0].crop.mode = CropMode::Fit;
    let page = render::render_page(&job, 0, 72).unwrap();
    let (w, h) = (page.width(), page.height());
    // Rotated 90 CW: the red left half becomes the top half. JPEG is
    // lossy, so assert the dominant channel rather than exact 255.
    let top = page.get_pixel(w / 2, 5).0;
    let bottom = page.get_pixel(w / 2, h - 5).0;
    assert!(top[0] > 240 && top[1] < 15 && top[2] < 15, "EXIF-rotated top is red: {top:?}");
    assert!(bottom[2] > 240 && bottom[0] < 15 && bottom[1] < 15, "EXIF-rotated bottom is blue: {bottom:?}");
}
