use crate::*;
use windows::Win32::UI::Controls::Dialogs::*;

pub unsafe fn choose_files(hwnd: HWND) -> Vec<std::path::PathBuf> {
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> = "Semua berkas (*.*)\0*.*\0\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_NODEREFERENCELINKS
            | OFN_EXPLORER
            | OFN_ALLOWMULTISELECT,
        ..Default::default()
    };
    if !(unsafe { GetOpenFileNameW(&mut dialog) }).as_bool() {
        return Vec::new();
    }
    use std::os::windows::ffi::OsStringExt;
    let mut paths = path
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty());
    let Some(first) = paths.next() else {
        return Vec::new();
    };
    let first = std::path::PathBuf::from(std::ffi::OsString::from_wide(first));
    if let Some(name) = paths.next() {
        std::iter::once(name)
            .chain(paths)
            .take(32)
            .map(|name| first.join(std::ffi::OsString::from_wide(name)))
            .collect()
    } else {
        vec![first]
    }
}

fn parent_folder(path: &str) -> &str {
    std::path::Path::new(path)
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
}

impl Window {
    pub(crate) unsafe fn draw_shelf(&mut self, c: &Canvas, state: &Shared) {
        let width = state.data.settings.width;
        let x = 70.;
        let cw = (width - 88) as f32;
        let count = state.data.shelf_files.len();
        let narrow = cw < 400.;
        let back_visible = narrow && self.shelf_detail && count > 0;
        if back_visible {
            let back = (x, 26., 28., 28.);
            surface::icon_ghost(
                self,
                c,
                back,
                7.,
                "chevron-left",
                15.,
                surface::GHOST_INK,
                INK,
                surface::GHOST_HOVER_FILL,
                Action::ShelfList,
            );
        }
        let title_x = if back_visible { x + 36. } else { x };
        c.design_text(
            i18n::tr("Berkas"),
            (title_x, 23., 88., 28.),
            (18., 700, 0),
            INK,
        );

        let error = state.status == "Berkas tidak tersedia";
        let add_w = 78.;
        let clear_w = 76.;
        let actions_w = add_w + if count > 0 { clear_w + 6. } else { 0. };
        let subtitle_x = title_x + 76.;
        let subtitle_w = (x + cw - actions_w - 8. - subtitle_x).max(0.);
        if subtitle_w > 48. {
            if error {
                c.design_text(
                    i18n::tr("Berkas tidak tersedia"),
                    (subtitle_x, 30., subtitle_w, 16.),
                    (9.5, 600, 0),
                    0xe0858c,
                );
            } else if count > 0 {
                let total_size: u64 = state.data.shelf_files.iter().map(|f| f.size).sum();
                let summary = i18n::format!(
                    "{} berkas · {}",
                    "{} files · {}",
                    count,
                    crate::ui::format_file_size(total_size)
                );
                c.design_text(
                    &summary,
                    (subtitle_x, 30., subtitle_w, 16.),
                    (9.5, 500, 0),
                    MUTED,
                );
            }
        }

        if count > 0 {
            let clear_b = (x + cw - add_w - 6. - clear_w, 32., clear_w, 24.);
            surface::ghost_button(
                self,
                c,
                clear_b,
                7.,
                i18n::tr("Kosongkan"),
                9.5,
                surface::GHOST_INK,
                surface::DANGER_INK,
                surface::DANGER_HOVER_FILL,
                Action::ClearShelfFiles,
            );
        }

        let add_b = (x + cw - add_w, 32., add_w, 24.);
        surface::solid_button(
            self,
            c,
            add_b,
            7.,
            i18n::tr("+ Tambah"),
            9.5,
            surface::SHELF_PRIMARY,
            surface::SHELF_PRIMARY_HOVER,
            surface::SHELF_PRIMARY_INK,
            Action::PickShelfFiles,
        );

        if count == 0 {
            let mid = x + cw / 2.;
            c.polygon(
                &[
                    (mid - 23., 96.),
                    (mid - 7., 96.),
                    (mid - 1., 102.),
                    (mid + 23., 102.),
                    (mid + 23., 125.),
                    (mid - 23., 125.),
                ],
                0x9e7438,
            );
            c.rect(mid - 23., 105., 46., 25., 5., 0xe5a95c);
            c.line((mid - 16., 108.), (mid + 16., 108.), 1., 0xf5d6a3);
            c.design_text(
                i18n::tr("Parkir berkas di sini"),
                (x + 20., 141., cw - 40., 22.),
                (13., 700, render::DESIGN_CENTERED),
                INK,
            );
            c.design_text(
                i18n::tr("Tarik dari Explorer atau klik + Tambah untuk akses cepat & kirim ke AI"),
                (x + 28., 165., cw - 56., 20.),
                (9.5, 500, render::DESIGN_CENTERED),
                MUTED,
            );
            let pick_b = (mid - 58., 202., 116., 30.);
            surface::solid_button(
                self,
                c,
                pick_b,
                8.,
                i18n::tr("Pilih berkas"),
                10.5,
                surface::SHELF_PRIMARY,
                surface::SHELF_PRIMARY_HOVER,
                surface::SHELF_PRIMARY_INK,
                Action::PickShelfFiles,
            );
            return;
        }

        let show_list = !narrow || !self.shelf_detail;
        let left_w = if narrow {
            cw
        } else {
            (cw * 0.43).clamp(180., 224.)
        };
        let files = &state.data.shelf_files;
        let index = self.shelf_selected.min(count - 1);
        let file = &files[index];
        let detail = (!narrow || self.shelf_detail).then_some(file.path.as_str());
        let can_preview = detail.is_some_and(shelf::supports_preview);
        let preview_open = can_preview && self.shelf_preview_open;
        let preview_path = detail.filter(|_| preview_open);
        let rows = files
            .iter()
            .enumerate()
            .skip(self.list_offset)
            .take(4)
            .filter(|_| show_list);
        self.preview_worker
            .get_or_insert_with(|| shelf::Worker::new(self.preview_notify.clone()))
            .request(
                preview_path,
                detail.into_iter().chain(
                    rows.clone()
                        .map(|(_, file)| file.path.as_str())
                        .filter(|path| Some(*path) != detail),
                ),
            );

        if show_list {
            for (row, (i, file)) in rows.enumerate() {
                let y = 64. + row as f32 * 47.;
                let row_b = (x, y, left_w, 42.);
                let selected = self.shelf_selected == i;
                let light = c.hover_amount(row_b, self.figma_hover(row_b));
                let sel = c.animate_value(row_b, 2, f32::from(selected), motion::STATE);
                let fill_alpha = sel.max(light * 0.85);
                if fill_alpha > 0.01 {
                    let a = (fill_alpha * 255.).round().clamp(1., 255.) as u32;
                    let rgb = motion::mix(surface::TONAL, surface::TONAL_HOVER, light * 0.6);
                    c.rect(row_b.0, row_b.1, row_b.2, row_b.3, 9., (a << 24) | rgb);
                }
                if sel > 0.01 {
                    c.rect(
                        x + 4.,
                        y + 21. - 9. * sel,
                        2.5,
                        18. * sel,
                        1.25,
                        surface::SHELF_PRIMARY,
                    );
                }
                let native = self
                    .preview_worker
                    .as_ref()
                    .and_then(|worker| worker.icon(&file.path))
                    .is_some_and(|icon| {
                        c.file_icon(&file.path, icon, (x + 12., y + 11., 20.))
                            .is_ok()
                    });
                if !native {
                    let ext = std::path::Path::new(&file.name)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let (icon, ink, _) = crate::ui::file_category(&ext);
                    c.icon(icon, x + 14., y + 13., 16., ink);
                }
                c.design_text(
                    &file.name,
                    (x + 38., y + 6., left_w - 48., 16.),
                    (10.5, 600, 0),
                    INK,
                );
                let folder = parent_folder(&file.path);
                let meta = if folder.is_empty() {
                    crate::ui::format_file_size(file.size)
                } else {
                    format!("{} · {folder}", crate::ui::format_file_size(file.size))
                };
                c.design_text(
                    &meta,
                    (x + 38., y + 22., left_w - 48., 15.),
                    (8.5, 500, 0),
                    MUTED,
                );
                self.figma_hit(row_b, Action::SelectShelfFile(i));
            }
            if count > 4 {
                c.design_text(
                    &format!(
                        "{}–{} / {}",
                        self.list_offset + 1,
                        (self.list_offset + 4).min(count),
                        count
                    ),
                    (x, 250., left_w, 14.),
                    (8.5, 500, render::DESIGN_CENTERED),
                    MUTED,
                );
            }
        }
        if narrow && !self.shelf_detail {
            return;
        }

        let right_x = if narrow { x } else { x + left_w + 18. };
        let right_w = if narrow { cw } else { cw - left_w - 18. };
        if !narrow {
            surface::hairline_v(c, x + left_w + 9., 66., 194.);
        }

        let side = (right_w * 0.36).clamp(96., 118.);
        let p_x = right_x + 2.;
        let p_y = 70.;
        c.rect(p_x, p_y, side, side, 10., surface::TONAL);
        let preview = preview_path.and_then(|path| {
            self.preview_worker
                .as_ref()
                .and_then(|worker| worker.preview(path))
        });
        let mut drawn = false;
        match preview {
            Some(shelf::Preview::Image(bytes)) => {
                drawn = c
                    .image_preview(
                        &file.path,
                        bytes,
                        p_x + 5.,
                        p_y + 5.,
                        side - 10.,
                        side - 10.,
                        0.,
                    )
                    .is_ok();
            }
            Some(shelf::Preview::Text(text)) => {
                for (i, line) in text.lines().take(6).enumerate() {
                    c.design_text(
                        line,
                        (p_x + 7., p_y + 6. + i as f32 * 15., side - 14., 15.),
                        (8.5, 500, 0),
                        0xb8c2ce,
                    );
                }
                drawn = !text.is_empty();
            }
            _ => {}
        }
        let ext = std::path::Path::new(&file.name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let (cat_icon, cat_ink, cat_label) = crate::ui::file_category(&ext);
        if !drawn {
            let icon_sz = (side * 0.44).min(52.);
            let icon_x = p_x + (side - icon_sz) / 2.;
            let icon_y = p_y + (side - icon_sz - 16.) / 2.;
            let native = self
                .preview_worker
                .as_ref()
                .and_then(|worker| worker.icon(&file.path))
                .is_some_and(|image| {
                    c.file_icon(&file.path, image, (icon_x, icon_y, icon_sz))
                        .is_ok()
                });
            if !native {
                c.icon(cat_icon, icon_x + 8., icon_y + 8., icon_sz - 16., cat_ink);
            }
            c.design_text(
                if !preview_open {
                    cat_label
                } else if preview.is_none() {
                    i18n::tr("Memuat")
                } else {
                    i18n::tr("Preview gagal")
                },
                (p_x + 6., icon_y + icon_sz + 5., side - 12., 16.),
                (8.5, 500, render::DESIGN_CENTERED),
                MUTED,
            );
        }

        let info_x = p_x + side + 14.;
        let info_w = (right_x + right_w - 4. - info_x).max(80.);
        c.design_text(&file.name, (info_x, 70., info_w, 38.), (13., 700, 3), INK);
        let spec = format!("{cat_label} · {}", crate::ui::format_file_size(file.size));
        c.design_text(&spec, (info_x, 114., info_w, 16.), (9.5, 500, 0), MUTED);
        let folder = parent_folder(&file.path);
        if !folder.is_empty() {
            c.design_text(folder, (info_x, 130., info_w, 16.), (9., 500, 0), 0x9da8b5);
        }

        let can_ai =
            assistant::supports_file(std::path::Path::new(&file.path)) && !self.assistant.waiting();
        let util_y = 162.;
        let mut next_ux = info_x;
        if can_preview {
            let label = i18n::tr(if preview_open { "Tutup" } else { "Preview" });
            let uw = if can_ai {
                ((info_w - 6.) * 0.48).floor()
            } else {
                info_w.min(96.)
            };
            let b = (next_ux, util_y, uw, 26.);
            surface::tonal_button(
                self,
                c,
                b,
                8.,
                label,
                9.5,
                INK,
                preview_open,
                Action::ToggleShelfPreview(index),
            );
            next_ux += uw + 6.;
        }
        if can_ai {
            let uw = (right_x + right_w - 4. - next_ux).max(58.);
            let b = (next_ux, util_y, uw, 26.);
            surface::solid_button(
                self,
                c,
                b,
                8.,
                i18n::tr("Tanya AI"),
                9.5,
                surface::ASSISTANT_PRIMARY,
                surface::ASSISTANT_PRIMARY_HOVER,
                0xffffff,
                Action::AiFromShelf(index),
            );
        }

        surface::hairline_h(c, right_x + 2., 210., right_w - 6.);

        let act_y = 222.;
        let act_gap = 6.;
        let act_w = ((right_w - 4. - act_gap * 3.) / 4.).floor();
        let actions = [
            (i18n::tr("Buka"), Action::OpenShelfFile(index), true, false),
            (
                i18n::tr("Folder"),
                Action::OpenFileFolder(index),
                false,
                false,
            ),
            (i18n::tr("Salin"), Action::CopyFilePath(index), false, false),
            (
                i18n::tr("Hapus"),
                Action::RemoveShelfFile(index),
                false,
                true,
            ),
        ];
        for (i, (label, act, primary, danger)) in actions.into_iter().enumerate() {
            let bx = right_x + 2. + i as f32 * (act_w + act_gap);
            let b = (bx, act_y, act_w, 30.);
            let (ink, hover_ink, hover_fill) = if danger {
                (surface::DANGER_INK, 0xffffff, surface::DANGER_HOVER_FILL)
            } else if primary {
                (INK, 0xffffff, surface::TONAL_HOVER)
            } else {
                (surface::GHOST_INK, INK, surface::GHOST_HOVER_FILL)
            };
            surface::ghost_button(self, c, b, 8., label, 10., ink, hover_ink, hover_fill, act);
        }
    }
}
