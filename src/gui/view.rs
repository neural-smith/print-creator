// Rendering: every visible region of the view. State and
// subscriptions live in `super` (mod.rs); this module only builds
// element trees from that state, per GPUI Kit's ownership rules.

use super::*;
use crate::{tr, trf, trn};

// Rendering. Regions are `render_<area>` methods; controls are the shared
// GPUI Component ones, sized by tier, colored only from theme tokens
// (PDF user-data colors and preview geometry excepted, documented inline).
// ---------------------------------------------------------------------------

impl PrintCreatorView {
    fn help_text(&self, text: &str, cx: &App) -> AnyElement {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text.to_string())
            .into_any_element()
    }

    fn section_title(&self, title: &str, summary: &str, cx: &App) -> AnyElement {
        // No Badge here: GPUI Kit's Badge is an absolute-positioned overlay
        // bubble (it belongs on a wrapped element's corner), and the summary
        // text already carries the count ("24 photos").
        h_flex()
            .items_baseline()
            .gap_2()
            .w_full()
            .child(div().font_medium().child(title.to_string()))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(summary.to_string()),
            )
            .into_any_element()
    }

    fn cm_pair(
        &self,
        a_label: &str,
        a: &Entity<InputState>,
        b_label: &str,
        b: &Entity<InputState>,
        cx: &App,
    ) -> AnyElement {
        Form::new()
            .columns(2)
            .child(
                Field::new().label(a_label.to_string()).child(
                    NumberInput::new(a)
                        .small()
                        .accessibility_label(a_label.to_string())
                        .suffix(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("cm"),
                        ),
                ),
            )
            .child(
                Field::new().label(b_label.to_string()).child(
                    NumberInput::new(b)
                        .small()
                        .accessibility_label(b_label.to_string())
                        .suffix(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("cm"),
                        ),
                ),
            )
            .into_any_element()
    }

    fn int_field(&self, label: &str, entity: &Entity<InputState>) -> AnyElement {
        Form::new()
            .child(
                Field::new().label(label.to_string()).child(
                    NumberInput::new(entity)
                        .small()
                        .accessibility_label(label.to_string()),
                ),
            )
            .into_any_element()
    }

    fn slider_row(
        &self,
        label: &str,
        state: &Entity<SliderState>,
        value_text: String,
        _cx: &App,
    ) -> AnyElement {
        h_flex()
            .items_center()
            .gap_2()
            .child(div().w(px(112.0)).text_sm().child(label.to_string()))
            .child(div().flex_1().min_w_0().child(Slider::new(state)))
            .child(div().w(px(56.0)).text_sm().text_right().child(value_text))
            .into_any_element()
    }

    fn render_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title_row = h_flex()
            .items_center()
            .gap_3()
            .px_4()
            .pt_3()
            .pb_2()
            .child(div().text_base().font_semibold().child(crate::APP_NAME))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!("Photo print layout studio")),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!("Theme")),
            )
            .child(
                div()
                    .w(px(176.0))
                    .child(Select::new(&self.sel_appearance).small()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!("Language")),
            )
            .child(
                div()
                    .w(px(168.0))
                    .child(Select::new(&self.sel_language).small()),
            )
            .child(
                Button::new("about")
                    .ghost()
                    .small()
                    .icon(IconName::Info)
                    .label(tr!("About"))
                    .on_click(cx.listener(|this, _, window, cx| this.show_about(window, cx))),
            );

        let mut toolbar = h_flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .px_4()
            .pb_3()
            .child(
                Button::new("add-photos")
                    .small()
                    .icon(IconName::ImagePlus)
                    .label(tr!("Add photos…"))
                    .on_click(cx.listener(|this, _, window, cx| this.pick_photos(window, cx))),
            );

        #[cfg(not(target_arch = "wasm32"))]
        {
            toolbar = toolbar
                .child(
                    DropdownButton::new("import-menu")
                        .small()
                        .button(
                            Button::new("import")
                                .small()
                                .icon(IconName::FolderOpen)
                                .label(tr!("Import")),
                        )
                        .dropdown_menu(|menu, _, _| {
                            menu.menu("Add folder…", Box::new(AddFolder))
                                .menu("Import digiKam templates…", Box::new(ImportTemplates))
                                .separator()
                                .menu("Load job…", Box::new(LoadJob))
                        }),
                )
                .child(
                    DropdownButton::new("save-menu")
                        .small()
                        .button(
                            Button::new("save")
                                .small()
                                .icon(IconName::Save)
                                .label(tr!("Save")),
                        )
                        .dropdown_menu(|menu, _, _| {
                            menu.menu("Save job…", Box::new(SaveJobFile))
                                .menu("Save template XML…", Box::new(SaveTemplateXml))
                        }),
                )
                .child(
                    Button::new("copy-cli")
                        .ghost()
                        .small()
                        .icon(IconName::Copy)
                        .label(tr!("Copy CLI command"))
                        .tooltip(tr!("Copy a Bash command that reproduces the current job, including all photo settings"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.copy_cli_command(window, cx)
                        })),
                );
        }
        #[cfg(target_arch = "wasm32")]
        {
            toolbar = toolbar
                .child(
                    Button::new("open-project")
                        .ghost()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label(tr!("Open project…"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.pick_load_job(window, cx)),
                        ),
                )
                .child(
                    Button::new("save-project")
                        .ghost()
                        .small()
                        .icon(IconName::Save)
                        .label(tr!("Save project"))
                        .on_click(cx.listener(|this, _, window, cx| this.save_job(window, cx))),
                );
        }

        let export_disabled = self.exporting
            || (IS_WEB && self.job.photos.is_empty())
            || (!IS_WEB
                && self.job.output.target != OutputTarget::Printer
                && self.job.output.path.as_os_str().is_empty());
        let export_icon = if self.job.output.target == OutputTarget::Printer {
            IconName::Printer
        } else {
            IconName::Download
        };
        let mut export = Button::new("export")
            .primary()
            .small()
            .icon(export_icon)
            .label(export_action_label(self.job.output.target))
            .loading(self.exporting)
            .on_click(cx.listener(|this, _, window, cx| this.start_export(window, cx)));
        export = export.disabled(export_disabled);
        if export_disabled && !self.exporting {
            export = export.tooltip(if IS_WEB {
                tr!("Add at least one photo first")
            } else {
                tr!("Choose a destination in Output first")
            });
        }
        toolbar = toolbar.child(div().flex_1()).child(export);

        v_flex()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(title_row)
            .child(toolbar)
            .into_any_element()
    }

    fn render_page_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let matched = PAGE_PRESETS.iter().any(|name| {
            Page::from_name(name).map_or(false, |p| {
                (p.width_mm - self.job.page.width_mm).abs() < 0.02
                    && (p.height_mm - self.job.page.height_mm).abs() < 0.02
            })
        });
        let placeholder = if matched {
            String::new()
        } else {
            trf!(
                "Custom — {width} × {height} cm",
                width = format!("{:.2}", self.job.page.width_mm / 10.0),
                height = format!("{:.2}", self.job.page.height_mm / 10.0)
            )
        };
        v_flex()
            .gap_3()
            .child(
                Form::new().child(
                    Field::new()
                        .label(tr!("Paper preset"))
                        .child(
                            Select::new(&self.sel_page)
                                .small()
                                .placeholder(placeholder)
                                .accessibility_label("Paper preset"),
                        ),
                ),
            )
            .child(self.cm_pair(tr!("Width"), &self.in_page_w.clone(), tr!("Height"), &self.in_page_h.clone(), cx))
            .child(
                h_flex().gap_2().items_center().child(
                    Button::new("rotate-paper")
                        .ghost()
                        .small()
                        .icon(IconName::RotateCw)
                        .label(tr!("Rotate paper"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            std::mem::swap(
                                &mut this.job.page.width_mm,
                                &mut this.job.page.height_mm,
                            );
                            this.sync_page_inputs(window, cx);
                            this.after_model_change(cx);
                        })),
                ),
            )
            .child(Form::new().child(
                Field::new().label("DPI").child(
                    NumberInput::new(&self.in_dpi)
                        .small()
                        .accessibility_label("DPI (export resolution)"),
                ),
            ))
            .child(
                Checkbox::new("auto-rotate")
                    .label(tr!("Auto-rotate photos"))
                    .checked(self.job.auto_rotate)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.job.auto_rotate = *checked;
                        this.after_model_change(cx);
                    })),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Checkbox::new("disable-crop")
                            .label(tr!("Do not crop photos"))
                            .checked(self.job.disable_crop)
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.job.disable_crop = *checked;
                                this.after_model_change(cx);
                            })),
                    )
                    .child(self.help_text(
                        tr!("Fit the whole photo inside its frame; empty frame space shows the paper background."),
                        cx,
                    )),
            )
            .child(
                Field::new()
                    .label(tr!("Paper color"))
                    .child(ColorPicker::new(&self.color_bg))
                    .into_any_element(),
            )
            .into_any_element()
    }

    fn render_layout_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind_ix = match self.job.layout {
            Layout::Grid { .. } => 0,
            Layout::Adaptive { .. } => 1,
            Layout::Template { .. } => 2,
        };
        let mut section = v_flex().gap_3().child(
            Field::new().label(tr!("Layout type")).child(
                RadioGroup::vertical("layout-type")
                    .children([tr!("Grid"), tr!("Adaptive"), tr!("digiKam template")])
                    .selected_index(Some(kind_ix))
                    .on_change(cx.listener(|this, ix: &usize, window, cx| {
                        this.set_layout_kind(*ix, window, cx);
                    })),
            ),
        );

        match &self.job.layout.clone() {
            Layout::Grid { .. } => {
                section = section
                    .child(
                        Form::new()
                            .columns(2)
                            .child(
                                Field::new().label(tr!("Rows")).child(
                                    NumberInput::new(&self.in_rows)
                                        .small()
                                        .accessibility_label("Rows"),
                                ),
                            )
                            .child(
                                Field::new().label(tr!("Columns")).child(
                                    NumberInput::new(&self.in_cols)
                                        .small()
                                        .accessibility_label("Columns"),
                                ),
                            ),
                    )
                    .child(self.cm_pair(
                        tr!("Margin"),
                        &self.in_margin.clone(),
                        tr!("Gap"),
                        &self.in_gap.clone(),
                        cx,
                    ));
            }
            Layout::Adaptive { .. } => {
                section = section
                    .child(self.int_field(tr!("Photos per page"), &self.in_photos_per_page.clone()))
                    .child(self.cm_pair(
                        tr!("Margin"),
                        &self.in_margin.clone(),
                        tr!("Gap"),
                        &self.in_gap.clone(),
                        cx,
                    ));
            }
            Layout::Template {
                name,
                slots,
                auto_rotate,
            } => {
                let name = name.clone();
                let slots = slots.clone();
                let auto_rotate = *auto_rotate;
                section = section
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                Checkbox::new("borderless-templates")
                                    .label(tr!("Borderless template"))
                                    .checked(self.job.borderless_templates)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.job.borderless_templates = *checked;
                                        this.after_model_change(cx);
                                    })),
                            )
                            .child(self.help_text(
                                tr!("Expand template frames to the paper edges and remove the spacing between adjacent frames."),
                                cx,
                            )),
                    )
                    .child(
                        Form::new().child(
                            Field::new().label(tr!("Template")).child(
                                Select::new(&self.sel_template)
                                    .small()
                                    .placeholder(if name.is_empty() {
                                        "Choose a template".to_string()
                                    } else {
                                        name.clone()
                                    })
                                    .accessibility_label("digiKam template"),
                            ),
                        ),
                    )
                    .child(
                        Checkbox::new("template-auto-rotate")
                            .label(tr!("Template auto-rotate"))
                            .checked(auto_rotate)
                            .on_change(cx.listener(|this, checked, _, cx| {
                                if let Layout::Template { auto_rotate, .. } =
                                    &mut this.job.layout
                                {
                                    *auto_rotate = *checked;
                                }
                                this.after_model_change(cx);
                            })),
                    )
                    .child(self.help_text(
                        &crate::i18n::fill(trn!("{count} photo frame", "{count} photo frames", slots.len() as u64), &[("count", slots.len().to_string())]),
                        cx,
                    ));

                for (ix, slot) in slots.iter().enumerate() {
                    let Some(ui) = self.frame_uis.get(ix) else {
                        break;
                    };
                    let frame_id = ui.id;
                    let can_remove = slots.len() > 1;
                    let header = trf!(
                        "Frame {number} — {width} × {height} cm",
                        number = ix + 1,
                        width = format!("{:.2}", slot.width / 10.0),
                        height = format!("{:.2}", slot.height / 10.0)
                    );
                    let content = v_flex()
                        .gap_2()
                        .child(self.cm_pair(tr!("X"), &ui.x.clone(), tr!("Y"), &ui.y.clone(), cx))
                        .child(self.cm_pair(
                            tr!("Width"),
                            &ui.w.clone(),
                            tr!("Height"),
                            &ui.h.clone(),
                            cx,
                        ))
                        .child(
                            h_flex().gap_2().child(
                                Button::new(("frame-remove", frame_id))
                                    .ghost()
                                    .small()
                                    .icon(IconName::X)
                                    .label(tr!("Remove frame"))
                                    .disabled(!can_remove)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.remove_frame(frame_id, window, cx);
                                    })),
                            ),
                        )
                        .into_any_element();
                    let frame_open = self.open_frames.contains(&frame_id);
                    section = section.child(
                        Accordion::new(("frame-accordion", frame_id))
                            .on_toggle_click(cx.listener(move |this, indices: &[usize], _, cx| {
                                if indices.contains(&0) {
                                    if !this.open_frames.contains(&frame_id) {
                                        this.open_frames.push(frame_id);
                                    }
                                } else {
                                    this.open_frames.retain(|id| *id != frame_id);
                                }
                                cx.notify();
                            }))
                            .item(move |item| {
                                item.title(SharedString::from(header))
                                    .open(frame_open)
                                    .child(content)
                            }),
                    );
                }
                section = section.child(
                    Button::new("add-frame")
                        .outline()
                        .small()
                        .icon(IconName::Plus)
                        .label(tr!("Add frame"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Layout::Template { slots, .. } = &mut this.job.layout {
                                slots.push(RectMm {
                                    x: 5.0,
                                    y: 5.0,
                                    width: 40.0,
                                    height: 50.0,
                                });
                            }
                            this.rebuild_frame_uis(window, cx);
                            this.after_model_change(cx);
                        })),
                );
            }
        }
        section.into_any_element()
    }

    fn set_layout_kind(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let current = match self.job.layout {
            Layout::Grid { .. } => 0,
            Layout::Adaptive { .. } => 1,
            Layout::Template { .. } => 2,
        };
        if ix == current {
            return;
        }
        match ix {
            0 => {
                self.job.layout = Layout::Grid {
                    rows: 2,
                    columns: 2,
                    margin_mm: 5.0,
                    gap_mm: 3.0,
                };
                self.frame_uis.clear();
            }
            1 => {
                self.job.layout = Layout::Adaptive {
                    photos_per_page: 4,
                    margin_mm: 5.0,
                    gap_mm: 3.0,
                };
                self.frame_uis.clear();
            }
            _ => {
                if let Some(t) = self.templates.first().cloned() {
                    t.apply(&mut self.job);
                    self.rebuild_frame_uis(window, cx);
                }
            }
        }
        self.sync_all(window, cx);
        self.preview_page = 0;
        self.after_model_change(cx);
    }

    fn remove_frame(&mut self, frame_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self.frame_uis.iter().position(|u| u.id == frame_id) else {
            return;
        };
        if let Layout::Template { slots, .. } = &mut self.job.layout {
            if slots.len() > 1 && pos < slots.len() {
                slots.remove(pos);
            }
        }
        self.rebuild_frame_uis(window, cx);
        self.after_model_change(cx);
    }

    fn render_photos_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.job.photos.is_empty() {
            let empty = v_flex().gap_2().child(self.help_text(
                if IS_WEB {
                    tr!("Import photos or drag them onto the page. Dropping a folder adds every supported image inside it.")
                } else {
                    tr!("Add photos, or drop image files or folders anywhere in the window.")
                },
                cx,
            ));
            return empty.into_any_element();
        }

        let mut list = v_flex().gap_1().w_full();
        for (ix, ui) in self.photo_uis.clone_ids().into_iter().enumerate() {
            let photo = &self.job.photos[ix];
            let filename = photo
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let compact = if filename.chars().count() > 32 {
                format!("{}…", filename.chars().take(31).collect::<String>())
            } else {
                filename.clone()
            };
            let selected = self.selected_photo_id == Some(ui);
            let mut row = Button::new(("photo-row", ui))
                .small()
                .w_full()
                .label(format!("{}. {} · ×{}", ix + 1, compact, photo.copies))
                .aria_selected(selected)
                .tooltip(photo.path.display().to_string())
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.selected_photo_id = Some(ui);
                    cx.notify();
                }));
            row = if selected { row.primary() } else { row.ghost() };
            list = list.child(row);
        }

        let mut section = v_flex().gap_3().child(list);
        if let Some(ix) = self.selected_photo_id.and_then(|id| self.photo_index(id)) {
            section = section.child(self.render_photo_editor(ix, cx));
        }
        #[cfg(target_arch = "wasm32")]
        {
            section = section.child(
                h_flex().gap_2().child(
                    Button::new("web-clear-all-2")
                        .ghost()
                        .small()
                        .label(tr!("Clear all"))
                        .on_click(cx.listener(|this, _, _window, cx| {
                            crate::web_assets::clear();
                            this.job.photos.clear();
                            this.photo_uis.clear();
                            this.selected_photo_id = None;
                            this.set_status(tr!("All photos cleared"), false);
                            cx.notify();
                        })),
                ),
            );
        }
        section.into_any_element()
    }

    fn render_photo_editor(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let ui_id = self.photo_uis[ix].id;
        let photo = self.job.photos[ix].clone();
        let ui = &self.photo_uis[ix];
        let no_crop = self.job.disable_crop;

        let mut editor = v_flex()
            .gap_3()
            .child(div().font_medium().child(tr!("Selected photo")))
            .child(
                Form::new().child(
                    Field::new().label(tr!("Copies")).child(
                        NumberInput::new(&ui.copies)
                            .small()
                            .accessibility_label("Copies of this photo"),
                    ),
                ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new(("photo-rotate-l", ui_id))
                            .ghost()
                            .small()
                            .icon(IconName::RotateCcw)
                            .label(tr!("Rotate left"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(i) = this.photo_index(ui_id) {
                                    this.job.photos[i].rotation -= 90;
                                }
                                this.after_model_change(cx);
                            })),
                    )
                    .child(
                        Button::new(("photo-rotate-r", ui_id))
                            .ghost()
                            .small()
                            .icon(IconName::RotateCw)
                            .label(tr!("Rotate right"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(i) = this.photo_index(ui_id) {
                                    this.job.photos[i].rotation += 90;
                                }
                                this.after_model_change(cx);
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{}°", photo.rotation.rem_euclid(360))),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Checkbox::new(("flip-h", ui_id))
                            .label(tr!("Flip horizontal"))
                            .checked(photo.flip_h)
                            .on_change(cx.listener(move |this, checked, _, cx| {
                                if let Some(i) = this.photo_index(ui_id) {
                                    this.job.photos[i].flip_h = *checked;
                                }
                                this.after_model_change(cx);
                            })),
                    )
                    .child(
                        Checkbox::new(("flip-v", ui_id))
                            .label(tr!("Flip vertical"))
                            .checked(photo.flip_v)
                            .on_change(cx.listener(move |this, checked, _, cx| {
                                if let Some(i) = this.photo_index(ui_id) {
                                    this.job.photos[i].flip_v = *checked;
                                }
                                this.after_model_change(cx);
                            })),
                    ),
            )
            .child(
                Field::new().label(tr!("Image placement")).child(
                    RadioGroup::horizontal(("crop-mode", ui_id))
                        .children([tr!("Fill / crop"), tr!("Fit / no crop")])
                        .selected_index(Some(match photo.crop.mode {
                            CropMode::Fill => 0,
                            CropMode::Fit => 1,
                        }))
                        .disabled(no_crop)
                        .on_change(cx.listener(move |this, ix: &usize, _, cx| {
                            if let Some(i) = this.photo_index(ui_id) {
                                this.job.photos[i].crop.mode = if *ix == 0 {
                                    CropMode::Fill
                                } else {
                                    CropMode::Fit
                                };
                            }
                            this.after_model_change(cx);
                        })),
                ),
            );

        if no_crop {
            editor = editor.child(self.help_text(
                tr!("Global no-crop is on, so this photo fits entirely inside its frame."),
                cx,
            ));
        } else if photo.crop.mode == CropMode::Fill {
            editor = editor
                .child(self.slider_row(
                    tr!("Zoom"),
                    &ui.zoom.clone(),
                    format!("{:.2}×", photo.crop.zoom),
                    cx,
                ))
                .child(self.slider_row(
                    tr!("Crop X"),
                    &ui.focal_x.clone(),
                    format!("{}%", (photo.crop.focal_x * 100.0).round()),
                    cx,
                ))
                .child(self.slider_row(
                    tr!("Crop Y"),
                    &ui.focal_y.clone(),
                    format!("{}%", (photo.crop.focal_y * 100.0).round()),
                    cx,
                ));
        }

        editor = editor.child(
            Form::new().child(
                Field::new()
                    .label(tr!("Custom caption"))
                    .child(Input::new(&ui.caption).small()),
            ),
        );

        let mut actions = h_flex().gap_2().items_center().child(
            Button::new(("photo-up", ui_id))
                .ghost()
                .small()
                .icon(IconName::ArrowUp)
                .label(tr!("Move up"))
                .tooltip(tr!("Move this photo earlier in the layout"))
                .disabled(ix == 0)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(i) = this.photo_index(ui_id) {
                        this.move_photo(i, -1, cx);
                    }
                })),
        );
        actions = actions.child(
            Button::new(("photo-down", ui_id))
                .ghost()
                .small()
                .icon(IconName::ArrowDown)
                .label(tr!("Move down"))
                .tooltip(tr!("Move this photo later in the layout"))
                .disabled(ix + 1 >= self.job.photos.len())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(i) = this.photo_index(ui_id) {
                        this.move_photo(i, 1, cx);
                    }
                })),
        );
        actions = actions.child(div().flex_1()).child(
            Button::new(("photo-remove", ui_id))
                .outline()
                .small()
                .icon(IconName::X)
                .label(tr!("Remove"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(i) = this.photo_index(ui_id) {
                        this.remove_photo(i, cx);
                    }
                })),
        );
        editor.child(actions).into_any_element()
    }

    fn render_captions_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = v_flex().gap_3().child(
            Form::new().child(
                Field::new().label(tr!("Captions")).child(
                    Select::new(&self.sel_caption_kind)
                        .small()
                        .accessibility_label("Caption type"),
                ),
            ),
        );
        if self.job.caption.kind == CaptionType::Custom {
            section = section
                .child(Form::new().child(
                    Field::new().label(tr!("Custom text")).child(
                        Input::new(&self.in_caption_custom).small(),
                    ),
                ))
                .child(self.help_text(
                    "{filename} {stem} {date} {comment} {width} {height} {index} {exif:Make} {exif:Model}",
                    cx,
                ));
        }
        section = section
            .child(
                Form::new().child(
                    Field::new().label(tr!("Font family")).child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.in_font_family).small()),
                            )
                            .child({
                                #[allow(unused_mut)]
                                let mut b = Button::new("choose-font")
                                    .outline()
                                    .small()
                                    .label(tr!("Choose font…"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        #[cfg(not(target_arch = "wasm32"))]
                                        this.start_dialog(DialogKind::FontFile, window, cx);
                                        #[cfg(target_arch = "wasm32")]
                                        let _ = (this, window, cx);
                                    }));
                                #[cfg(not(target_arch = "wasm32"))]
                                {
                                    b = b.disabled(self.dialog_pending);
                                }
                                b
                            }),
                    ),
                ),
            )
            .child(
                Form::new().child(
                    Field::new().label(tr!("Font size")).child(
                        NumberInput::new(&self.in_caption_size)
                            .small()
                            .accessibility_label("Caption font size in centimeters")
                            .suffix(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("cm"),
                            ),
                    ),
                ),
            );
        section = section.child(
            Field::new()
                .label(tr!("Caption color"))
                .child(ColorPicker::new(&self.color_caption))
                .into_any_element(),
        );
        section = section.child(self.slider_row(
            tr!("Backdrop"),
            &self.slider_backdrop.clone(),
            format!(
                "{}%",
                (self.job.caption.backdrop_opacity as f32 / 255.0 * 100.0).round()
            ),
            cx,
        ));
        if let Some(font_file) = &self.job.caption.font_file {
            section = section
                .child(self.help_text(&trf!("Font file: {path}", path = font_file.display()), cx));
        }
        section.into_any_element()
    }

    fn render_presets_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = v_flex()
            .gap_3()
            .child(Form::new().child(
                Field::new()
                    .label(tr!("Save current settings as a preset"))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.in_preset_name).small()),
                            )
                            .child(
                                Button::new("save-preset")
                                    .outline()
                                    .small()
                                    .label(tr!("Save preset"))
                                    .disabled(self.preset_name.trim().is_empty())
                                    .on_click(cx.listener(|this, _, _, cx| this.save_preset(cx))),
                            ),
                    ),
            ))
            .child(
                Checkbox::new("save-preset-default")
                    .label(tr!("Make it the default profile"))
                    .checked(self.save_preset_default)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.save_preset_default = *checked;
                        cx.notify();
                    })),
            )
            .child(self.help_text(
                &format!(
                    "The default profile is loaded when Print Creator starts. Stored in {location}.",
                    location = PresetStore::storage_description()
                ),
                cx,
            ));

        if self.presets.presets.is_empty() {
            section = section.child(self.help_text(tr!("No saved presets yet."), cx));
        } else {
            let mut list = v_flex().gap_1().w_full();
            for preset in self.presets.presets.clone() {
                let name = preset.name.clone();
                let is_default = self.presets.is_default(&name);
                let load_id = name.clone();
                let default_id = name.clone();
                let delete_id = name.clone();
                list = list.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div().flex_1().min_w_0().child(
                                Button::new((
                                    ElementId::from("preset-load"),
                                    SharedString::from(load_id.clone()),
                                ))
                                .ghost()
                                .small()
                                .w_full()
                                .label(name.clone())
                                .tooltip(tr!("Load this preset"))
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.load_preset(&load_id, window, cx)
                                    },
                                )),
                            ),
                        )
                        .child(
                            Button::new((
                                ElementId::from("preset-default"),
                                SharedString::from(default_id.clone()),
                            ))
                            .ghost()
                            .small()
                            .icon(IconName::Star)
                            .toggled(is_default)
                            .tooltip(if is_default {
                                tr!("Default profile (click to unset)")
                            } else {
                                tr!("Set as default profile")
                            })
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.toggle_preset_default(&default_id, cx),
                            )),
                        )
                        .child(
                            Button::new((
                                ElementId::from("preset-delete"),
                                SharedString::from(delete_id.clone()),
                            ))
                            .ghost()
                            .small()
                            .icon(IconName::X)
                            .tooltip(tr!("Delete this preset"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.delete_preset(&delete_id, cx)
                                }),
                            ),
                        ),
                );
            }
            section = section.child(list);
        }
        section.into_any_element()
    }

    fn render_output_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.render_output_section_desktop(cx)
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.render_output_section_web(cx)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn render_output_section_desktop(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = v_flex().gap_3().child(
            Form::new().child(
                Field::new().label(tr!("Destination type")).child(
                    Select::new(&self.sel_output_target)
                        .small()
                        .accessibility_label("Destination type"),
                ),
            ),
        );

        match self.job.output.target {
            OutputTarget::Pdf
            | OutputTarget::Images
            | OutputTarget::Gimp
            | OutputTarget::Printer => {}
        }
        if matches!(
            self.job.output.target,
            OutputTarget::Pdf | OutputTarget::Images | OutputTarget::Gimp
        ) {
            let is_pdf = self.job.output.target == OutputTarget::Pdf;
            section = section.child(
                Form::new().child(
                    Field::new()
                        .label(if is_pdf { "PDF file" } else { "Output folder" })
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&self.in_output_path).small()),
                                )
                                .child(
                                    Button::new("browse-output")
                                        .outline()
                                        .small()
                                        .label(tr!("Browse…"))
                                        .disabled(self.dialog_pending)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_dialog(
                                                if is_pdf {
                                                    DialogKind::OutputPdf
                                                } else {
                                                    DialogKind::OutputFolder
                                                },
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        ),
                ),
            );
            section = section.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("use-documents")
                            .ghost()
                            .small()
                            .label(tr!("Use Documents"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.job.output.path = if is_pdf {
                                    paths::default_pdf_path()
                                } else {
                                    paths::default_images_dir()
                                };
                                if is_pdf {
                                    this.pdf_path = this.job.output.path.clone();
                                } else {
                                    this.image_dir = this.job.output.path.clone();
                                }
                                set_text(
                                    &this.in_output_path,
                                    &this.job.output.path.to_string_lossy(),
                                    window,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(self.help_text(
                        if is_pdf {
                            tr!("Multipage PDF (one file)")
                        } else {
                            tr!("One page-0001 file per sheet")
                        },
                        cx,
                    )),
            );
            if self.job.output.path.as_os_str().is_empty() {
                section = section.child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::Info)
                                .small()
                                .text_color(cx.theme().warning),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().warning)
                                .child(tr!("Choose a destination to export")),
                        ),
                );
            }
        } else {
            section = section
                .child(Form::new().child(
                    Field::new().label(tr!("Printer name")).child(
                        Input::new(&self.in_printer).small(),
                    ),
                ))
                .child(self.help_text(
                    tr!("Blank uses the system default printer. Sends a temporary PDF to CUPS; no PDF file is saved."),
                    cx,
                ));
        }

        if matches!(
            self.job.output.target,
            OutputTarget::Images | OutputTarget::Gimp
        ) {
            section = section.child(
                Form::new().child(
                    Field::new().label(tr!("Page image format")).child(
                        Select::new(&self.sel_image_format)
                            .small()
                            .accessibility_label("Page image format"),
                    ),
                ),
            );
            if self.job.output.image_format != ImageFormat::Jpeg {
                section = section
                    .child(self.help_text(tr!("PNG and TIFF page images are lossless."), cx));
            }
        }

        let show_jpeg_quality = match self.job.output.target {
            OutputTarget::Pdf | OutputTarget::Printer => !self.job.output.preserve_original_quality,
            OutputTarget::Images | OutputTarget::Gimp => {
                self.job.output.image_format == ImageFormat::Jpeg
            }
        };
        if matches!(
            self.job.output.target,
            OutputTarget::Pdf | OutputTarget::Printer
        ) {
            section = section
                .child(
                    Checkbox::new("preserve-quality")
                        .label(tr!("Preserve source image pixels"))
                        .checked(self.job.output.preserve_original_quality)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.job.output.preserve_original_quality = *checked;
                            cx.notify();
                        })),
                )
                .child(self.help_text(
                    tr!("Embed photos at their original resolution (lossless PDF, larger file). Cropping still happens in PDF geometry."),
                    cx,
                ));
        }
        if show_jpeg_quality {
            section = section.child(self.slider_row(
                tr!("JPEG quality"),
                &self.slider_jpeg.clone(),
                format!("{}%", self.job.output.jpeg_quality),
                cx,
            ));
        }
        if self.job.output.target != OutputTarget::Printer {
            section = section
                .child(
                    Form::new().child(
                        Field::new()
                            .label(tr!("If the destination already exists"))
                            .child(
                                Select::new(&self.sel_conflict)
                                    .small()
                                    .accessibility_label("If the destination already exists"),
                            ),
                    ),
                )
                .child(self.help_text(
                    tr!("Rename keeps existing files and adds -1, -2, … to the new export's name."),
                    cx,
                ))
                .child(
                    Checkbox::new("open-folder")
                        .label(tr!("Open destination folder after export"))
                        .checked(self.job.output.open_folder)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.job.output.open_folder = *checked;
                            cx.notify();
                        })),
                );
        }
        section.into_any_element()
    }

    #[cfg(target_arch = "wasm32")]
    fn render_output_section_web(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = v_flex().gap_3().child(
            Checkbox::new("web-preserve")
                .label(tr!("Preserve source pixels (lossless PDF)"))
                .checked(self.job.output.preserve_original_quality)
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.job.output.preserve_original_quality = *checked;
                    cx.notify();
                })),
        );
        if !self.job.output.preserve_original_quality {
            section = section
                .child(self.slider_row(
                    "DPI",
                    &self.slider_web_dpi.clone(),
                    format!("{}", self.job.dpi),
                    cx,
                ))
                .child(self.slider_row(
                    tr!("JPEG quality"),
                    &self.slider_jpeg.clone(),
                    format!("{}%", self.job.output.jpeg_quality),
                    cx,
                ));
        }
        section = section
            .child(
                Form::new().child(
                    Field::new()
                        .label(tr!("Filename"))
                        .child(Input::new(&self.in_output_path).small()),
                ),
            )
            .child(self.help_text(
                tr!("Photos and PDFs stay in your browser; nothing is uploaded."),
                cx,
            ));
        section.into_any_element()
    }

    fn render_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pages = self.job.page_count();
        let page_info = trf!(
            "{preset} · {width} × {height} cm",
            preset = page_preset_name(self.job.page),
            width = format!("{:.2}", self.job.page.width_mm / 10.0),
            height = format!("{:.2}", self.job.page.height_mm / 10.0)
        );
        let area_text = match preview_layout_area(self.job.page, &self.job.layout) {
            Some(area) => trf!(
                " · layout area {width} × {height} cm",
                width = format!("{:.2}", area.width / 10.0),
                height = format!("{:.2}", area.height / 10.0)
            ),
            None => match &self.job.layout {
                Layout::Template { slots, .. } => crate::i18n::fill(
                    trn!(
                        " · {count} template frame",
                        " · {count} template frames",
                        slots.len() as u64
                    ),
                    &[("count", slots.len().to_string())],
                ),
                _ => String::new(),
            },
        };

        let mut header = h_flex()
            .items_center()
            .gap_3()
            .px_4()
            .pt_3()
            .pb_2()
            .child(div().font_medium().child(tr!("Print preview")))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{page_info}{area_text}")),
            )
            .child(div().flex_1());
        if pages > 0 {
            header = header.child(
                Pagination::new("preview-pages")
                    .compact()
                    .current_page(self.preview_page + 1)
                    .total_pages(pages)
                    .on_click(cx.listener(|this, page: &usize, _, cx| {
                        this.preview_page = page.saturating_sub(1);
                        this.preview_key.clear();
                        cx.notify();
                    })),
            );
            header = header.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(trf!(
                        "Page {current} of {pages}",
                        current = self.preview_page + 1,
                        pages = pages
                    )),
            );
        }

        let preview_content: AnyElement = if let Some(image) = &self.preview_image {
            let image_size = self.preview_size;
            let page = self.job.page;
            let layout = self.job.layout.clone();
            let borderless = self.job.borderless_templates;
            let (paper_color, frame_color) = (cx.theme().primary, cx.theme().warning);
            let guides = canvas(
                move |bounds, _, _| bounds,
                move |_bounds, bounds, window, _cx| {
                    paint_preview_guides(
                        bounds,
                        page,
                        image_size,
                        &layout,
                        borderless,
                        paper_color,
                        frame_color,
                        window,
                    );
                },
            )
            .absolute()
            .inset_0();
            // Explicit pixel size from the measured surface (see
            // preview_area): GPUI's img contain-fit path overflows at
            // display scale factors != 1.0, which also misaligned the
            // guides. Fill within our own contain rect instead.
            let (img_w, img_h) = match self.preview_area {
                Some(area) => {
                    let paper = contain_rect(bnd(point(px(0.0), px(0.0)), area), image_size);
                    (paper.size.width, paper.size.height)
                }
                None => (
                    px(image_size.0.max(1) as f32),
                    px(image_size.1.max(1) as f32),
                ),
            };
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(image.clone())
                        .id("preview-image")
                        .w(img_w)
                        .h(img_h)
                        .object_fit(ObjectFit::Fill),
                )
                .child(guides)
                .into_any_element()
        } else if self.preview_pending {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr!("Rendering preview…")),
                )
                .into_any_element()
        } else {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .px_6()
                .child(
                    Icon::new(IconName::ImagePlus)
                        .size(px(40.0))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(div().font_medium().child(tr!("No photos yet")))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .text_center()
                        .child(
                            tr!("Add photos to build your print layout. You can also drop image files or folders anywhere in the window."),
                        ),
                )
                .child(
                    Button::new("empty-add-photos")
                        .primary()
                        .small()
                        .icon(IconName::Plus)
                        .label(tr!("Add photos…"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.pick_photos(window, cx)
                        })),
                )
                .into_any_element()
        };

        let entity = cx.entity().downgrade();
        let mut surface = div()
            .relative()
            .size_full()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .on_prepaint(move |bounds, _window, cx| {
                let size = bounds.size;
                let _ = entity.update(cx, |this, cx| {
                    if this.preview_area != Some(size) {
                        this.preview_area = Some(size);
                        cx.notify();
                    }
                });
            })
            .child(preview_content);

        if self.preview_image.is_some() {
            surface = surface.child(
                div()
                    .absolute()
                    .bottom_3()
                    .left_3()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .text_xs()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(div().size_2().rounded_full().bg(cx.theme().primary))
                            .child(tr!("Paper edge")),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(div().size_2().rounded_full().bg(cx.theme().warning))
                            .child(tr!("Image frames")),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr!("Guides aren't printed")),
                    ),
            );
        }
        if self.preview_pending {
            surface = surface.child(
                div()
                    .absolute()
                    .top_3()
                    .right_3()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .text_xs()
                    .child(Spinner::new().xsmall())
                    .child(tr!("Updating preview")),
            );
        }

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(header)
            .child(div().flex_1().min_h_0().px_4().pb_4().child(surface))
            .into_any_element()
    }

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.exporting || self.importing || self.preview_pending;
        let mut left = h_flex().items_center().gap_2().min_w_0();
        if self.status_is_error {
            left = left.child(
                Icon::new(IconName::Info)
                    .small()
                    .text_color(cx.theme().warning),
            );
        }
        if busy {
            left = left.child(Spinner::new().xsmall());
        }
        left = left.child(div().text_sm().truncate().child(self.status.clone()));

        let images = self
            .job
            .photos
            .iter()
            .map(|p| p.copies as usize)
            .sum::<usize>();
        let flavor = self.applied_flavor.unwrap_or(Flavor::Mocha);
        let mut right = h_flex().items_center().gap_3().text_sm();
        if IS_WEB {
            right = right.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!("Private · Local processing")),
            );
        }
        right = right
            .child(div().text_color(cx.theme().muted_foreground).child(format!(
                "{} · {}",
                crate::i18n::fill(
                    trn!(
                        "{count} page",
                        "{count} pages",
                        self.job.page_count() as u64
                    ),
                    &[("count", self.job.page_count().to_string())]
                ),
                crate::i18n::fill(
                    trn!("{count} image", "{count} images", images as u64),
                    &[("count", images.to_string())]
                )
            )))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(flavor.label()),
            );

        StatusBar::new().left(left).right(right).into_any_element()
    }
}

trait PhotoUiIds {
    fn clone_ids(&self) -> Vec<u64>;
}
impl PhotoUiIds for Vec<PhotoUi> {
    fn clone_ids(&self) -> Vec<u64> {
        self.iter().map(|u| u.id).collect()
    }
}

fn stroke_rect(window: &mut Window, rect: Bounds<Pixels>, color: Hsla, width: f32, dashed: bool) {
    let mut path = PathBuilder::stroke(px(width));
    if dashed {
        path = path.dash_array(&[px(6.0), px(4.0)]);
    }
    path.move_to(rect.origin);
    path.line_to(point(rect.right(), rect.top()));
    path.line_to(point(rect.right(), rect.bottom()));
    path.line_to(point(rect.left(), rect.bottom()));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_preview_guides(
    bounds: Bounds<Pixels>,
    page: Page,
    image_size: (u32, u32),
    layout: &Layout,
    borderless: bool,
    paper_color: Hsla,
    frame_color: Hsla,
    window: &mut Window,
) {
    let paper = contain_rect(bounds, image_size);
    stroke_rect(window, paper, paper_color, 2.0, false);
    if let Some(area) = preview_layout_area(page, layout) {
        if area.x > 0.0 {
            let rect = preview_mm_rect(page, paper, area);
            stroke_rect(window, rect, frame_color, 1.5, true);
        }
    }
    if let Layout::Template { slots, .. } = layout {
        let adjusted = if borderless {
            crate::layout::borderless_template_slots(slots, page)
        } else {
            slots.clone()
        };
        for slot in &adjusted {
            let rect = preview_mm_rect(page, paper, *slot);
            stroke_rect(window, rect, frame_color, 1.5, true);
        }
    }
}

impl Render for PrintCreatorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_theme(window, cx);
        self.maybe_queue_preview(window, cx);

        let page_content = self.render_page_section(cx);
        let layout_content = self.render_layout_section(cx);
        let photos_content = self.render_photos_section(cx);
        let captions_content = self.render_captions_section(cx);
        let output_content = self.render_output_section(cx);

        let page_summary = page_preset_name(self.job.page);
        let layout_summary = match &self.job.layout {
            Layout::Grid { rows, columns, .. } => {
                trf!("Grid {rows}×{columns}", rows = rows, columns = columns)
            }
            Layout::Adaptive {
                photos_per_page, ..
            } => {
                trf!("Adaptive · {count} per page", count = photos_per_page)
            }
            Layout::Template { name, .. } => {
                if name.is_empty() {
                    tr!("digiKam template").to_string()
                } else {
                    name.clone()
                }
            }
        };
        let photos_summary = crate::i18n::fill(
            trn!(
                "{count} photo",
                "{count} photos",
                self.job.photos.len() as u64
            ),
            &[("count", self.job.photos.len().to_string())],
        );
        let captions_summary = match self.job.caption.kind {
            CaptionType::None => "Off".to_string(),
            CaptionType::Filename => tr!("Filename").to_string(),
            CaptionType::DateTime => tr!("EXIF date/time").to_string(),
            CaptionType::Comment => tr!("EXIF comment").to_string(),
            CaptionType::Custom => tr!("Custom text").to_string(),
        };
        let output_summary = if IS_WEB {
            tr!("PDF download").to_string()
        } else {
            output_target_name(self.job.output.target).to_string()
        };

        let page_title = self.section_title(tr!("Page"), &page_summary, cx);
        let layout_title = self.section_title(tr!("Layout"), &layout_summary, cx);
        let photos_title = self.section_title(tr!("Photos"), &photos_summary, cx);
        let captions_title = self.section_title(tr!("Captions"), &captions_summary, cx);
        let output_title = self.section_title(tr!("Output"), &output_summary, cx);
        let presets_content = self.render_presets_section(cx);
        let presets_summary = match &self.presets.default_name {
            Some(name) => trf!(
                "{count} saved · default “{name}”",
                count = self.presets.presets.len(),
                name = name
            ),
            None => trf!("{count} saved", count = self.presets.presets.len()),
        };
        let presets_title = self.section_title(tr!("Presets"), &presets_summary, cx);

        let open = [
            self.open_sections.contains(&0),
            self.open_sections.contains(&1),
            self.open_sections.contains(&2),
            self.open_sections.contains(&3),
            self.open_sections.contains(&4),
            self.open_sections.contains(&5),
        ];
        let inspector = Accordion::new("inspector")
            .multiple(true)
            .on_toggle_click(cx.listener(|this, indices: &[usize], _, cx| {
                this.open_sections = indices.to_vec();
                cx.notify();
            }))
            .item(move |item| item.title(page_title).open(open[0]).child(page_content))
            .item(move |item| item.title(layout_title).open(open[1]).child(layout_content))
            .item(move |item| item.title(photos_title).open(open[2]).child(photos_content))
            .item(move |item| {
                item.title(captions_title)
                    .open(open[3])
                    .child(captions_content)
            })
            .item(move |item| item.title(output_title).open(open[4]).child(output_content))
            .item(move |item| {
                item.title(presets_title)
                    .open(open[5])
                    .child(presets_content)
            });

        let sidebar = div()
            .id("inspector-scroll")
            .overflow_y_scroll()
            .h_full()
            .w_full()
            .min_w_0()
            .child(v_flex().gap_3().p_3().child(inspector));

        let header = self.render_header(cx);
        let preview = self.render_preview(cx);
        let status_bar = self.render_status_bar(cx);

        let root = div()
            .id("print-creator-root")
            .track_focus(&self.focus)
            .key_context("PrintCreator")
            .on_action(cx.listener(Self::on_action_export))
            .on_action(cx.listener(Self::on_action_add_photos))
            .on_action(cx.listener(Self::on_action_add_folder))
            .on_action(cx.listener(Self::on_action_import_templates))
            .on_action(cx.listener(Self::on_action_load_job))
            .on_action(cx.listener(Self::on_action_save_job))
            .on_action(cx.listener(Self::on_action_save_template))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let selections = paths.paths().to_vec();
                    if selections.is_empty() {
                        this.set_status(
                            tr!("Drop local image files or folders (file paths are required)"),
                            true,
                        );
                        cx.notify();
                    } else {
                        this.scan_and_add(selections, window, cx);
                    }
                }
                #[cfg(target_arch = "wasm32")]
                let _ = (this, paths, window, cx);
            }))
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(header)
            .child(
                div().flex_1().min_h_0().child(
                    gpui_kit::component::resizable::h_resizable("main-split")
                        .child(
                            gpui_kit::component::resizable::resizable_panel()
                                .size(px(380.0))
                                .size_range(px(280.0)..px(560.0))
                                .fixed()
                                .child(sidebar),
                        )
                        .child(preview),
                ),
            )
            .child(status_bar);

        root
    }
}
