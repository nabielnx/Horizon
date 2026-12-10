use crate::*;
use windows::Win32::UI::Controls::Dialogs::*;

pub fn prompt_bounds(width: i32) -> input::Bounds {
    input::Bounds {
        x: 106,
        y: 226,
        width: (width - 226).max(60),
        height: 38,
    }
}

pub const KEY_BOUNDS: input::Bounds = input::Bounds {
    x: 222,
    y: 230,
    width: 448,
    height: 32,
};
pub const MODEL_BOUNDS: input::Bounds = input::Bounds {
    x: 222,
    y: 288,
    width: 448,
    height: 32,
};
pub const URL_BOUNDS: input::Bounds = input::Bounds {
    x: 222,
    y: 346,
    width: 448,
    height: 32,
};

pub unsafe fn sync_edit(hwnd: HWND, w: &mut Window, width: i32, show: bool) {
    let visible = if w.settings {
        w.page == assistant::SETTINGS_PAGE
    } else {
        show && w.page == assistant::PAGE
    };
    if w.settings && visible == w.ai_input_visible {
        return;
    }
    if visible && w.ai_input.is_invalid() {
        let Ok(instance) = (unsafe { GetModuleHandleW(None) }) else {
            return;
        };
        let style = input::style()
            | if w.settings {
                WINDOW_STYLE(0x20)
            } else {
                WINDOW_STYLE(0)
            };
        let Ok(edit) = (unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                style,
                0,
                0,
                100,
                36,
                Some(hwnd),
                None,
                Some(instance.into()),
                None,
            )
        }) else {
            return;
        };
        w.ai_input = edit;
        if w.input_brush.is_invalid() {
            w.input_brush = unsafe { CreateSolidBrush(input::FIELD_COLORREF) };
        }
        let font = if w.input_font.is_invalid() {
            HFONT(unsafe { GetStockObject(DEFAULT_GUI_FONT) }.0)
        } else {
            w.input_font
        };
        unsafe {
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
            if w.settings {
                w.input_proc = std::mem::transmute::<isize, WNDPROC>(old);
            }
            input::configure(
                edit,
                font,
                i18n::tr(if w.settings {
                    "Tempel API key"
                } else {
                    "Tanya Asisten…"
                }),
                if w.settings { 512 } else { 1500 },
            );
        }
    }
    if w.settings && visible {
        for (slot, cue, limit) in [
            (&mut w.ai_model_input, "ID model", 160),
            (&mut w.ai_url_input, "https://api.example.com/v1", 420),
        ] {
            if slot.is_invalid() {
                let Ok(instance) = GetModuleHandleW(None) else {
                    return;
                };
                let Ok(edit) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    w!(""),
                    input::style(),
                    0,
                    0,
                    100,
                    36,
                    Some(hwnd),
                    None,
                    Some(instance.into()),
                    None,
                ) else {
                    return;
                };
                *slot = edit;
                input::configure(
                    edit,
                    HFONT(GetStockObject(DEFAULT_GUI_FONT).0),
                    i18n::tr(cue),
                    limit,
                );
                SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
            }
        }
        refresh_provider(w);
    }
    if !w.ai_input.is_invalid() {
        let bounds = if w.settings {
            KEY_BOUNDS
        } else {
            prompt_bounds(width)
        };
        unsafe { input::place(w.ai_input, bounds, visible, w.dpi) };
        if !visible && w.settings {
            let _ = unsafe { SetWindowTextW(w.ai_input, w!("")) };
            for (edit, bounds) in [
                (w.ai_model_input, MODEL_BOUNDS),
                (w.ai_url_input, URL_BOUNDS),
            ] {
                if !edit.is_invalid() {
                    input::place(edit, bounds, false, w.dpi);
                }
            }
        }
        w.ai_input_visible = visible;
    }
}

pub unsafe fn refresh_provider(w: &mut Window) {
    if w.ai_model_input.is_invalid() || w.ai_url_input.is_invalid() {
        return;
    }
    let settings = &w.shared.borrow().data.settings;
    let _ = SetWindowTextW(w.ai_input, w!(""));
    let _ = SetWindowTextW(
        w.ai_model_input,
        &HSTRING::from(assistant::model(settings, settings.ai_provider)),
    );
    let _ = SetWindowTextW(w.ai_url_input, &HSTRING::from(&settings.ai_endpoint));
    input::place(w.ai_model_input, MODEL_BOUNDS, true, w.dpi);
    input::place(
        w.ai_url_input,
        URL_BOUNDS,
        settings.ai_provider == assistant::CUSTOM,
        w.dpi,
    );
}

fn key_state(w: &mut Window) -> bool {
    *w.assistant.configured.get_or_insert_with(|| {
        !w.offscreen
            && assistant::Connection::credential(&w.shared.borrow().data.settings)
                .and_then(|target| assistant::load_key(&target).ok().flatten())
                .is_some()
    })
}

pub unsafe fn choose_files(hwnd: HWND) -> Vec<std::path::PathBuf> {
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> =
        "PDF, TXT, Markdown, PNG, JPEG, WebP\0*.pdf;*.txt;*.md;*.png;*.jpg;*.jpeg;*.webp\0\0"
            .encode_utf16()
            .collect();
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
            .take(assistant::MAX_ATTACHMENTS + 1)
            .map(|name| first.join(std::ffi::OsString::from_wide(name)))
            .collect()
    } else {
        vec![first]
    }
}

impl Window {
    pub unsafe fn draw_assistant(&mut self, c: &Canvas, width: i32) {
        if !self.offscreen {
            let path = self
                .shared
                .borrow()
                .store
                .with_file_name("assistant-chats.json");
            self.assistant.load_history(&path);
        }
        let ready = key_state(self);
        let (provider_name, model_name) = {
            let s = &self.shared.borrow().data.settings;
            let provider = assistant::PROVIDERS[s.ai_provider.min(assistant::PROVIDERS.len() - 1)];
            let model = assistant::model(s, s.ai_provider).to_owned();
            (provider, model)
        };
        let x = 70.;
        let w = width as f32 - 88.;
        let waiting = self.assistant.waiting();
        let chat_count = self.assistant.chats.as_ref().map_or(0, Vec::len);
        let has_strip = !self.assistant.attachments.is_empty()
            || (!waiting && !self.assistant.history_open && self.assistant.latest.is_some());
        let panel = (x, 56., w, if has_strip { 132. } else { 162. });
        unsafe {
            let title = i18n::tr("Asisten");
            let title_w = c.design_measure(title, 150., (18., 700, 0)).0.ceil();
            c.design_text(title, (x, 21., title_w + 6., 26.), (18., 700, 0), INK);

            let hist_label = if chat_count > 0 {
                format!("{} ({chat_count})", i18n::tr("Riwayat"))
            } else {
                i18n::tr("Riwayat").to_owned()
            };
            let hist_w =
                (c.design_measure(&hist_label, 120., (9.5, 600, 0)).0 + 14.).clamp(54., 94.);
            let new_w = 48.;
            let new_b = (x + w - new_w, 25., new_w, 24.);
            let hist_b = (new_b.0 - 4. - hist_w, 25., hist_w, 24.);

            let model_text = if ready {
                let short_model = model_name.rsplit('/').next().unwrap_or(&model_name);
                if short_model.is_empty() {
                    provider_name.to_owned()
                } else {
                    format!("{provider_name} · {short_model}")
                }
            } else {
                i18n::tr("Atur API key").to_owned()
            };
            let pill_x = x + title_w + 10.;
            let max_pill_w = (hist_b.0 - 8. - pill_x).max(0.);
            if max_pill_w >= 48. {
                let pill_w = (c.design_measure(&model_text, max_pill_w, (9.5, 600, 0)).0 + 12.)
                    .min(max_pill_w);
                let pill_b = (pill_x, 25., pill_w, 24.);
                surface::ghost_button(
                    self,
                    c,
                    pill_b,
                    7.,
                    &model_text,
                    9.5,
                    if ready { surface::GHOST_INK } else { 0xf5c26b },
                    if ready { INK } else { 0xffd78a },
                    surface::GHOST_HOVER_FILL,
                    Action::SettingsAt(assistant::SETTINGS_PAGE),
                );
            }

            if self.assistant.history_open {
                surface::tonal_button(
                    self,
                    c,
                    hist_b,
                    7.,
                    &hist_label,
                    9.5,
                    0xffffff,
                    true,
                    Action::AiHistory,
                );
            } else {
                surface::ghost_button(
                    self,
                    c,
                    hist_b,
                    7.,
                    &hist_label,
                    9.5,
                    surface::GHOST_INK,
                    INK,
                    surface::GHOST_HOVER_FILL,
                    Action::AiHistory,
                );
            }
            surface::ghost_button(
                self,
                c,
                new_b,
                7.,
                i18n::tr("Baru"),
                9.5,
                INK,
                0xffffff,
                surface::GHOST_HOVER_FILL,
                Action::AiClear,
            );

            surface::hairline_h(c, x, 53., w);

            if self.assistant.history_open {
                let count = chat_count;
                self.assistant.history_offset =
                    self.assistant.history_offset.min(count.saturating_sub(3));
                if count == 0 {
                    c.design_text(
                        i18n::tr("Belum ada riwayat chat."),
                        (panel.0 + 16., panel.1 + 56., panel.2 - 32., 20.),
                        (10.5, 500, render::DESIGN_CENTERED),
                        MUTED,
                    );
                }
                for row in 0..3 {
                    let Some(index) = count.checked_sub(1 + row + self.assistant.history_offset)
                    else {
                        break;
                    };
                    let chat = &self.assistant.chats.as_ref().unwrap()[index];
                    let name: String = chat
                        .turns
                        .first()
                        .map_or("", |turn| &turn.question)
                        .chars()
                        .take(56)
                        .collect();
                    let turns = chat.turns.len();
                    let ry = panel.1 + 8. + row as f32 * 40.;
                    if row > 0 {
                        surface::hairline_h(c, panel.0 + 4., ry - 4., panel.2 - 8.);
                    }
                    let row_b = (panel.0, ry, panel.2 - 34., 32.);
                    let selected = self.assistant.selected_chat == Some(index);
                    let hover = c.hover_amount(row_b, self.figma_hover(row_b));
                    if selected || hover > 0.01 {
                        let a = (if selected { 1. } else { hover } * 255.)
                            .round()
                            .clamp(1., 255.) as u32;
                        let rgb = if selected {
                            motion::mix(surface::TONAL_ACTIVE, 0x323b4e, hover)
                        } else {
                            surface::TONAL
                        };
                        c.rect(row_b.0, row_b.1, row_b.2, row_b.3, 8., (a << 24) | rgb);
                    }
                    c.design_text(
                        &name,
                        (row_b.0 + 10., row_b.1 + 8., row_b.2 - 64., 16.),
                        (10., 500, 0),
                        INK,
                    );
                    c.design_text(
                        &format!("{turns}x"),
                        (row_b.0 + row_b.2 - 48., row_b.1 + 9., 38., 15.),
                        (8.5, 600, 4),
                        MUTED,
                    );
                    self.figma_hit(row_b, Action::AiOpenChat(index));

                    let del_b = (panel.0 + panel.2 - 28., ry, 28., 32.);
                    surface::ghost_button(
                        self,
                        c,
                        del_b,
                        7.,
                        "×",
                        12.,
                        MUTED,
                        surface::DANGER_INK,
                        surface::DANGER_HOVER_FILL,
                        Action::AiDeleteChat(index),
                    );
                }
            } else {
                self.draw_transcript(c, panel, ready, provider_name);
            }

            if !self.assistant.attachments.is_empty() {
                self.draw_attachment_row(c, width, waiting);
            } else if !waiting && !self.assistant.history_open && self.assistant.latest.is_some() {
                surface::ghost_button(
                    self,
                    c,
                    (x, 192., 54., 26.),
                    7.,
                    i18n::tr("Salin"),
                    9.5,
                    surface::GHOST_INK,
                    INK,
                    surface::GHOST_HOVER_FILL,
                    Action::AiCopy,
                );
                if let Some(task) = self
                    .assistant
                    .latest
                    .as_ref()
                    .and_then(|answer| answer.task.as_deref())
                {
                    let task_btn_w = 112.;
                    let title_x = x + 62.;
                    let title_w = (x + w - task_btn_w - 8. - title_x).max(0.);
                    if title_w > 50. {
                        c.design_text(task, (title_x, 197., title_w, 16.), (9.5, 500, 0), 0xb8c2ce);
                    }
                    surface::solid_button(
                        self,
                        c,
                        (x + w - task_btn_w, 192., task_btn_w, 26.),
                        7.,
                        i18n::tr("Tambah tugas"),
                        9.5,
                        surface::TASK_PRIMARY,
                        surface::TASK_PRIMARY_HOVER,
                        0xffffff,
                        Action::AiAddTask,
                    );
                }
            }

            let focused = !self.ai_input.is_invalid()
                && windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == self.ai_input;
            c.rect(x, 226., w, 38., 10., input::FIELD);
            if focused {
                c.outline(x, 226., w, 38., 10., 0x3b67ba);
            }

            if !waiting && !self.assistant.history_open {
                surface::icon_ghost(
                    self,
                    c,
                    (x + 4., 230., 30., 30.),
                    7.,
                    "paperclip",
                    15.,
                    surface::GHOST_INK,
                    INK,
                    surface::TONAL_ACTIVE,
                    Action::AiAttach,
                );
            }

            let mic_b = ((width - 116) as f32, 230., 30., 30.);
            let dictating = self.assistant.dictation.is_some();
            if dictating {
                surface::solid_button(
                    self,
                    c,
                    mic_b,
                    7.,
                    "…",
                    11.,
                    0x4a2029,
                    0x5e2834,
                    surface::DANGER_INK,
                    Action::AiVoice,
                );
            } else {
                surface::icon_ghost(
                    self,
                    c,
                    mic_b,
                    7.,
                    "mic-2",
                    15.,
                    surface::GHOST_INK,
                    INK,
                    surface::TONAL_ACTIVE,
                    Action::AiVoice,
                );
            }

            let send_b = ((width - 82) as f32, 230., 60., 30.);
            let send_ready = ready && !waiting;
            let send_label = i18n::tr(if waiting { "Menunggu" } else { "Kirim" });
            if send_ready {
                surface::solid_button(
                    self,
                    c,
                    send_b,
                    7.,
                    send_label,
                    9.5,
                    surface::ASSISTANT_PRIMARY,
                    surface::ASSISTANT_PRIMARY_HOVER,
                    0xffffff,
                    Action::AiSend,
                );
            } else {
                surface::tonal_button(
                    self,
                    c,
                    send_b,
                    7.,
                    send_label,
                    9.5,
                    surface::GHOST_INK,
                    true,
                    Action::AiSend,
                );
            }
        }
    }

    unsafe fn draw_attachment_row(&mut self, c: &Canvas, width: i32, waiting: bool) {
        let count = self.assistant.attachments.len();
        let left = 70;
        let available = width - left - 18;
        let fits = ((available + 5) / 93).max(1) as usize;
        let overflow = count > fits;
        let space = available - if overflow { 54 } else { 0 };
        let visible = (((space + 5) / 93).max(1) as usize).min(count);
        let last = count - visible;
        let offset = self.assistant.attachment_offset.min(last);
        self.assistant.attachment_offset = offset;
        let tile_width = ((space - (visible as i32 - 1) * 5) / visible as i32).min(155);
        let start = if overflow { left + 28 } else { left };
        if offset > 0 {
            surface::tonal_button(
                self,
                c,
                (left as f32, 192., 22., 26.),
                7.,
                "‹",
                11.,
                INK,
                false,
                Action::AiScrollAttachments(-1),
            );
        }
        if offset < last {
            surface::tonal_button(
                self,
                c,
                ((width - 40) as f32, 192., 22., 26.),
                7.,
                "›",
                11.,
                INK,
                false,
                Action::AiScrollAttachments(1),
            );
        }
        for index in offset..offset + visible {
            let x = start + (index - offset) as i32 * (tile_width + 5);
            let item = &self.assistant.attachments[index];
            c.rect(x as f32, 192., tile_width as f32, 26., 7., surface::TONAL);
            if let assistant::Attachment::Image(bytes) = item {
                let _ = c.attachment_thumbnail(
                    &format!(
                        "assistant-image-{}-{index}",
                        self.assistant.attachment_revision
                    ),
                    bytes,
                    (x as f32 + 4., 194., 22.),
                );
                c.design_text(
                    i18n::tr("Gambar"),
                    (x as f32 + 30., 197., (tile_width - 54) as f32, 16.),
                    (9.5, 500, 0),
                    INK,
                );
            } else {
                c.design_text(
                    item.name(),
                    (x as f32 + 8., 197., (tile_width - 32) as f32, 16.),
                    (9.5, 500, 0),
                    INK,
                );
            }
            if !waiting {
                let detach_b = ((x + tile_width - 22) as f32, 194., 20., 22.);
                surface::ghost_button(
                    self,
                    c,
                    detach_b,
                    6.,
                    "×",
                    11.,
                    MUTED,
                    surface::DANGER_INK,
                    surface::DANGER_HOVER_FILL,
                    Action::AiDetach(index),
                );
            }
        }
    }

    unsafe fn draw_transcript(
        &mut self,
        c: &Canvas,
        panel: (f32, f32, f32, f32),
        ready: bool,
        provider_name: &str,
    ) {
        let clip = (panel.0, panel.1 + 6., panel.2, panel.3 - 12.);
        let to_end = std::mem::take(&mut self.assistant.scroll_to_end);
        let mut messages = Vec::new();
        for turn in self.assistant.turns() {
            messages.push((
                true,
                turn.question.as_str(),
                turn.attachment.as_deref(),
                false,
            ));
            messages.push((false, turn.answer.reply.as_str(), None, false));
        }
        let attachment = self.assistant.attachment_name();
        if self.assistant.waiting() {
            messages.push((true, &self.assistant.prompt, attachment.as_deref(), false));
            messages.push((false, i18n::tr("Asisten sedang berpikir…"), None, true));
        } else if self.assistant.dictation.is_some() {
            messages.push((false, i18n::tr("Dikte aktif. Silakan bicara…"), None, true));
        } else if !self.assistant.notice.is_empty() {
            messages.push((false, i18n::tr(self.assistant.notice), None, true));
        }
        if messages.is_empty() {
            if !ready {
                let mid_y = panel.1 + (panel.3 - 64.) / 2.;
                c.design_text(
                    i18n::tr("Hubungkan penyedia AI di Pengaturan untuk mulai chat."),
                    (panel.0 + 16., mid_y, panel.2 - 32., 22.),
                    (11., 500, render::DESIGN_CENTERED),
                    MUTED,
                );
                let cta = (panel.0 + (panel.2 - 154.) / 2., mid_y + 32., 154., 32.);
                surface::solid_button(
                    self,
                    c,
                    cta,
                    9.,
                    i18n::tr("Buka Pengaturan AI"),
                    10.5,
                    surface::ASSISTANT_PRIMARY,
                    surface::ASSISTANT_PRIMARY_HOVER,
                    0xffffff,
                    Action::SettingsAt(assistant::SETTINGS_PAGE),
                );
            } else {
                c.design_text(
                    i18n::tr("Tanya Asisten, tempel gambar dengan Ctrl+V, atau klik mikrofon."),
                    (
                        panel.0 + 20.,
                        panel.1 + (panel.3 - 26.) / 2.,
                        panel.2 - 40.,
                        26.,
                    ),
                    (11., 500, render::DESIGN_CENTERED),
                    MUTED,
                );
            }
            self.assistant.scroll_max = 0.;
            self.assistant.scroll = 0.;
            return;
        }
        let mut y = 0.;
        let mut rows = Vec::with_capacity(messages.len());
        for (user, text, file, status) in messages {
            let w = if user { clip.2 * 0.78 } else { clip.2 };
            let text_pad_x = if user { 18. } else { 22. };
            let h = c
                .design_measure(text, w - text_pad_x, (11., 500, 3))
                .1
                .ceil();
            let header_h = if !user && !status { 14. } else { 0. };
            let total = h + header_h + if file.is_some() { 30. } else { 14. };
            rows.push((user, text, file, status, w, h, header_h, total, y));
            y += total + 7.;
        }
        let scroll_max = (y - 7. - clip.3).max(0.);
        let scroll = if to_end {
            scroll_max
        } else {
            self.assistant.scroll.clamp(0., scroll_max)
        };
        c.push_design_clip(clip);
        for (user, text, file, status, w, h, header_h, total, start) in rows {
            let y = clip.1 + start - scroll;
            if y + total <= clip.1 || y >= clip.1 + clip.3 {
                continue;
            }
            let x = if user { clip.0 + clip.2 - w } else { clip.0 };
            if user {
                c.rect(x, y, w, total, 9., 0x1c222e);
                c.design_text(text, (x + 9., y + 6., w - 18., h + 2.), (11., 500, 3), INK);
                if let Some(file) = file {
                    c.design_text(
                        file,
                        (x + 9., y + h + 9., w - 18., 16.),
                        (8.5, 500, 0),
                        0x9da8b5,
                    );
                }
            } else {
                c.rect(x, y, w, total, 9., 0x11151d);
                c.rect(
                    x + 2.,
                    y + 6.,
                    2.,
                    (total - 12.).max(4.),
                    1.,
                    if status {
                        0x5cb8d1
                    } else {
                        render::ASSISTANT_ACCENT
                    },
                );
                if header_h > 0. {
                    c.design_text(
                        provider_name,
                        (x + 12., y + 5., w - 20., 13.),
                        (8.5, 600, 0),
                        render::ASSISTANT_ACCENT,
                    );
                }
                c.design_text(
                    text,
                    (x + 12., y + 6. + header_h, w - 22., h + 2.),
                    (11., 500, 3),
                    if status { 0xb8c2ce } else { INK },
                );
            }
        }
        c.pop_design_clip();
        self.assistant.scroll_max = scroll_max;
        self.assistant.scroll = scroll;
    }

    fn ai_settings_button(
        &mut self,
        c: &Canvas,
        label: &str,
        b: (f32, f32, f32, f32),
        action: Action,
        (fill, hover_fill, border, ink): (u32, u32, u32, u32),
        bold: bool,
    ) {
        let hovered = self.pointer.0 as f32 >= b.0
            && (self.pointer.0 as f32) < b.0 + b.2
            && self.pointer.1 as f32 >= b.1
            && (self.pointer.1 as f32) < b.1 + b.3;
        let hover = c.hover_amount(b, hovered);
        let press = c.animate_value(b, 1, f32::from(self.pressed && hovered), motion::PRESS);
        let dy = if self.shared.borrow().data.settings.motion {
            press * 0.8
        } else {
            0.
        };
        c.rect(
            b.0,
            b.1 + dy,
            b.2,
            b.3,
            8.,
            motion::mix(fill, hover_fill, hover),
        );
        c.outline(b.0, b.1 + dy, b.2, b.3, 8., border);
        c.design_text(
            label,
            (b.0, b.1 + dy, b.2, b.3),
            (10.5, if bold { 600 } else { 500 }, render::DESIGN_CENTERED),
            ink,
        );
        self.hit(b.0 as i32, b.1 as i32, b.2 as i32, b.3 as i32, action);
    }

    pub unsafe fn draw_assistant_settings(&mut self, c: &Canvas, settings: &Settings) {
        let ready = key_state(self);
        let custom = settings.ai_provider == assistant::CUSTOM;
        let card_h = if custom { 358. } else { 300. };
        c.rect(206., 98., 480., card_h, 11., 0x151921);
        c.outline(206., 98., 480., card_h, 11., 0x232934);
        c.design_text(
            i18n::tr("Penyedia"),
            (222., 110., 448., 16.),
            (10., 600, 0),
            0x7d8796,
        );
        for (i, name) in assistant::PROVIDERS.into_iter().enumerate() {
            let selected = settings.ai_provider == i;
            let bx = 222. + (i % 3) as f32 * 151.;
            let by = 130. + (i / 3) as f32 * 38.;
            let style = if selected {
                (render::ASSISTANT_FILL, 0x253a60, 0x3f629e, 0xf2f6ff)
            } else {
                (0x1c212b, 0x262d3b, 0x2e3646, 0xcbd3df)
            };
            self.ai_settings_button(
                c,
                name,
                (bx, by, 146., 32.),
                Action::AiProvider(i),
                style,
                selected,
            );
        }
        for (bounds, label) in [
            (KEY_BOUNDS, "API key"),
            (MODEL_BOUNDS, "ID model"),
            (URL_BOUNDS, "URL dasar HTTPS"),
        ] {
            if bounds == URL_BOUNDS && !custom {
                continue;
            }
            let b = (
                bounds.x as f32,
                bounds.y as f32,
                bounds.width as f32,
                bounds.height as f32,
            );
            c.design_text(
                i18n::tr(label),
                (b.0, b.1 - 19., b.2, 16.),
                (10., 600, 0),
                0xcbd3df,
            );
            c.rect(b.0, b.1, b.2, b.3, 8., input::FIELD);
            c.outline(b.0, b.1, b.2, b.3, 8., 0x2e3646);
        }
        let buttons_y = if custom { 392. } else { 334. };
        self.ai_settings_button(
            c,
            i18n::tr("Simpan"),
            (222., buttons_y, 112., 34.),
            Action::AiSaveKey,
            (render::ASSISTANT_FILL, 0x263d66, 0x3b5a91, 0xdce8ff),
            true,
        );
        if ready {
            self.ai_settings_button(
                c,
                i18n::tr("Hapus key"),
                (342., buttons_y, 108., 34.),
                Action::AiDeleteKey,
                (0x24161a, 0x331c22, 0x4a242c, 0xf5b4be),
                true,
            );
        }
        let status = if !self.assistant.notice.is_empty() {
            self.assistant.notice
        } else if ready {
            "API key tersimpan di Windows."
        } else {
            "Belum ada API key."
        };
        let status_color = if ready && self.assistant.notice.is_empty() {
            render::TASK_ACCENT
        } else {
            0x8d97a6
        };
        c.design_text(
            i18n::tr(status),
            (222., buttons_y + 41., 448., 16.),
            (10., 500, 0),
            status_color,
        );
        c.design_text(
            i18n::tr("Saat dikirim, pesan dan lampiran diteruskan ke penyedia yang dipilih."),
            (208., 98. + card_h + 10., 476., 28.),
            (10., 500, 3),
            0x8d97a6,
        );
    }
}
