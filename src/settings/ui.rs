use super::icons as settings_icons;
use crate::*;

const X: f32 = 206.;
const W: f32 = 480.;
const BACKGROUND: u32 = 0x0d0f13;
const SIDEBAR: u32 = 0x11141a;
const CARD: u32 = 0x151921;
const CONTROL: u32 = 0x1c212b;
const CONTROL_HOVER: u32 = 0x262d3b;
const BORDER: u32 = 0x232934;
const CONTROL_BORDER: u32 = 0x2e3646;
const MUTED_TEXT: u32 = 0x8d97a6;
const CAPTION_TEXT: u32 = 0x7d8796;
const NAV_TEXT: u32 = 0x9ca6b5;
const NAV_ICON: u32 = 0x7c8696;
const ACCENT_BLUE: u32 = render::ASSISTANT_ACCENT;
const ACCENT_FOCUS: u32 = 0xff9317;
const ACCENT_WATER: u32 = 0x5cb8d1;
const ACCENT_MUSIC: u32 = 0x75e6ba;
const ACCENT_NOTIFY: u32 = 0xe5a95c;
const ACCENT_SLATE: u32 = 0x9da9d8;
const SWITCH_BLUE: u32 = 0x2e5ec4;
const SWITCH_WATER: u32 = 0x1e7891;
const SWITCH_MUSIC: u32 = 0x1b7a5e;
const SWITCH_NOTIFY: u32 = 0x9c6320;
const SWITCH_OFF: u32 = 0x252b36;
const DANGER_FILL: u32 = 0x24161a;
const DANGER_HOVER: u32 = 0x331c22;
const DANGER_BORDER: u32 = 0x4a242c;
const DANGER_INK: u32 = 0xf5b4be;

// Page indices stay stable for SettingsAt(page) and verification snapshots; sidebar order groups by workflow.
const PAGES: [(&str, &str, u32); 9] = [
    (
        "Tampilan",
        "Bentuk, ukuran, dan palet Horizon.",
        ACCENT_BLUE,
    ),
    (
        "Perilaku",
        "Gerak, bahasa, dan integrasi Windows.",
        ACCENT_BLUE,
    ),
    (
        "Fokus",
        "Ritme sesi kerja dan jeda istirahat.",
        ACCENT_FOCUS,
    ),
    (
        "Minum air",
        "Target dan jadwal pengingat hidrasi harian.",
        ACCENT_WATER,
    ),
    (
        "Musik",
        "Warna sampul, lirik sinkron, dan sumber media.",
        ACCENT_MUSIC,
    ),
    (
        "Notifikasi",
        "Suara pengingat dan jeda sebelum acara.",
        ACCENT_NOTIFY,
    ),
    (
        "Opasitas",
        "Atur transparansi tiap halaman dan mode idle secara terpisah.",
        ACCENT_SLATE,
    ),
    (
        "Tentang",
        "Versi aplikasi dan informasi penyimpanan lokal.",
        ACCENT_SLATE,
    ),
    (
        "AI",
        "Pilih penyedia, API key, dan model untuk Asisten Horizon.",
        ACCENT_BLUE,
    ),
];

const NAV_LAYOUT: [(usize, f32); 9] = [
    (0, 98.),
    (1, 132.),
    (6, 166.),
    (assistant::SETTINGS_PAGE, 232.),
    (2, 266.),
    (3, 300.),
    (4, 334.),
    (5, 368.),
    (7, 428.),
];

impl Window {
    fn settings_hover(&self, b: (f32, f32, f32, f32)) -> bool {
        self.pointer.0 as f32 >= b.0
            && (self.pointer.0 as f32) < b.0 + b.2
            && self.pointer.1 as f32 >= b.1
            && (self.pointer.1 as f32) < b.1 + b.3
    }

    fn settings_card(&self, c: &Canvas, x: f32, y: f32, width: f32, height: f32) {
        c.rect(x, y, width, height, 11., CARD);
        c.outline(x, y, width, height, 11., BORDER);
    }

    fn settings_divider(&self, c: &Canvas, x: f32, y: f32, width: f32) {
        c.rect(x + 14., y, width - 28., 1., 0., BORDER);
    }

    fn settings_caption(&self, c: &Canvas, text: &str, x: f32, y: f32, width: f32) {
        c.design_text(text, (x + 2., y, width, 16.), (10., 600, 0), CAPTION_TEXT);
    }

    fn settings_button(
        &self,
        c: &Canvas,
        b: (f32, f32, f32, f32),
        selected: bool,
        accent: u32,
    ) -> f32 {
        let hovered = self.settings_hover(b);
        let hover = c.hover_amount(b, hovered);
        let press = c.animate_value(b, 1, f32::from(self.pressed && hovered), motion::PRESS);
        let active = c.animate_value(b, 2, f32::from(selected), motion::STATE);
        let dy = if self.shared.borrow().data.settings.motion {
            press * 0.8
        } else {
            0.
        };
        let active_fill = motion::mix(0x18202c, accent, 0.24);
        let base = motion::mix(CONTROL, active_fill, active);
        let fill = motion::mix(base, CONTROL_HOVER, hover * (0.6 - active * 0.25));
        let active_border = motion::mix(CONTROL_BORDER, accent, 0.56);
        let border = motion::mix(CONTROL_BORDER, active_border, active.max(hover * 0.35));
        c.rect(b.0, b.1 + dy, b.2, b.3, 8., fill);
        c.outline(b.0, b.1 + dy, b.2, b.3, 8., border);
        dy
    }

    fn settings_action(
        &mut self,
        c: &Canvas,
        text: &str,
        b: (i32, i32, i32, i32),
        action: Action,
        selected: bool,
        accent: u32,
    ) {
        let bounds = (b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32);
        let dy = self.settings_button(c, bounds, selected, accent);
        let ink = if selected { 0xf8fafc } else { 0xd4dbe6 };
        c.design_text(
            text,
            (bounds.0, bounds.1 + dy, bounds.2, bounds.3),
            (
                10.5,
                if selected { 600 } else { 500 },
                render::DESIGN_CENTERED,
            ),
            ink,
        );
        self.hit(b.0, b.1, b.2, b.3, action);
    }

    fn settings_danger_action(
        &mut self,
        c: &Canvas,
        text: &str,
        b: (i32, i32, i32, i32),
        action: Action,
    ) {
        let bounds = (b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32);
        let hovered = self.settings_hover(bounds);
        let hover = c.hover_amount(bounds, hovered);
        let press = c.animate_value(bounds, 1, f32::from(self.pressed && hovered), motion::PRESS);
        let dy = if self.shared.borrow().data.settings.motion {
            press * 0.8
        } else {
            0.
        };
        c.rect(
            bounds.0,
            bounds.1 + dy,
            bounds.2,
            bounds.3,
            8.,
            motion::mix(DANGER_FILL, DANGER_HOVER, hover),
        );
        c.outline(
            bounds.0,
            bounds.1 + dy,
            bounds.2,
            bounds.3,
            8.,
            motion::mix(DANGER_BORDER, 0x6b323e, hover),
        );
        c.design_text(
            text,
            (bounds.0, bounds.1 + dy, bounds.2, bounds.3),
            (11., 600, render::DESIGN_CENTERED),
            DANGER_INK,
        );
        self.hit(b.0, b.1, b.2, b.3, action);
    }

    fn settings_value_row(
        &mut self,
        c: &Canvas,
        title: &str,
        value: &str,
        key: usize,
        step: i32,
        y: i32,
    ) {
        c.design_text(
            title,
            (X + 16., y as f32 + 13., 250., 20.),
            (11.5, 600, 0),
            INK,
        );
        self.settings_stepper(
            c,
            (X + W - 172., y as f32 + 7., 156., 30.),
            value,
            key,
            step,
        );
    }

    fn settings_stepper(
        &mut self,
        c: &Canvas,
        b: (f32, f32, f32, f32),
        value: &str,
        key: usize,
        step: i32,
    ) {
        let (x, y, width, height) = b;
        let button = 28.;
        c.rect(x, y, width, height, 8., CONTROL);
        c.outline(x, y, width, height, 8., CONTROL_BORDER);
        c.design_text(
            value,
            (x + button, y, width - button * 2., height),
            (10.5, 600, render::DESIGN_CENTERED),
            INK,
        );
        for (icon, left, delta) in [("minus", x, -step), ("plus", x + width - button, step)] {
            let hit = (left, y, button, height);
            let hovered = self.settings_hover(hit);
            let hover = c.hover_amount(hit, hovered);
            let press = c.animate_value(hit, 1, f32::from(self.pressed && hovered), motion::PRESS);
            let dy = if self.shared.borrow().data.settings.motion {
                press * 0.7
            } else {
                0.
            };
            if hover > 0.01 {
                c.rect(
                    left + 1.,
                    y + 1. + dy,
                    button - 2.,
                    height - 2.,
                    7.,
                    motion::mix(CONTROL, CONTROL_HOVER, hover),
                );
            }
            c.icon_centered_tinted(
                icon,
                (left, y + dy, button, height),
                12.5,
                motion::mix(0xaeb7c4, INK, hover),
            );
            self.hit(
                left as i32,
                y as i32,
                button as i32,
                height as i32,
                Action::Setting(key, delta),
            );
        }
        for divider in [x + button, x + width - button] {
            c.rect(divider, y + 6., 1., height - 12., 0., BORDER);
        }
    }

    fn settings_switch_row(
        &mut self,
        c: &Canvas,
        copy: (&str, &str),
        key: usize,
        on: bool,
        on_color: u32,
        y: i32,
    ) {
        let (title, detail) = copy;
        let b = (X + 4., y as f32 + 3., W - 8., 52.);
        let hovered = self.settings_hover(b);
        let hover = c.hover_amount(b, hovered);
        if hover > 0.01 {
            c.rect(
                b.0,
                b.1,
                b.2,
                b.3,
                8.,
                motion::mix(CARD, CONTROL, hover * 0.55),
            );
        }
        c.design_text(
            title,
            (X + 16., y as f32 + 10., 362., 18.),
            (11.5, 600, 0),
            INK,
        );
        c.design_text(
            detail,
            (X + 16., y as f32 + 30., 362., 16.),
            (10., 500, 0),
            MUTED_TEXT,
        );
        let track = (X + W - 60., y as f32 + 17., 44., 24.);
        let t = c.animate_value(track, 2, f32::from(on), motion::STATE);
        c.rect(
            track.0,
            track.1,
            track.2,
            track.3,
            12.,
            motion::mix(SWITCH_OFF, on_color, t),
        );
        c.outline(
            track.0,
            track.1,
            track.2,
            track.3,
            12.,
            motion::mix(0x384152, motion::mix(on_color, 0xffffff, 0.25), t),
        );
        let press = c.animate_value(b, 1, f32::from(self.pressed && hovered), motion::PRESS);
        c.rect(
            track.0 + 3. + 20. * t,
            track.1 + 3.,
            18. + press,
            18.,
            9.,
            motion::mix(0xc7d0dc, 0xf8fafc, t),
        );
        self.hit(
            b.0 as i32,
            b.1 as i32,
            b.2 as i32,
            b.3 as i32,
            Action::Setting(key, 1),
        );
    }

    fn settings_kv_row(&self, c: &Canvas, label: &str, value: &str, y: f32) {
        c.design_text(
            label,
            (X + 16., y + 12., 190., 18.),
            (11., 500, 0),
            MUTED_TEXT,
        );
        c.design_text(
            value,
            (X + 210., y + 12., W - 226., 18.),
            (11., 600, 4),
            INK,
        );
    }

    pub(crate) unsafe fn draw_settings(&mut self, c: &Canvas, state: &Shared) {
        unsafe {
            let s = &state.data.settings;
            c.rect(0., 0., 710., 550., 0., BACKGROUND);
            c.rect(0., 0., 184., 550., 0., SIDEBAR);
            c.rect(183., 0., 1., 550., 0., BORDER);

            let _ = c.design_asset(
                "horizon-brand",
                include_bytes!("../../assets/branding/app-icon.png"),
                (18., 18., 34., 34.),
            );
            c.design_text("Horizon", (61., 17., 112., 22.), (15.5, 700, 0), INK);
            c.design_text(
                i18n::tr("Pengaturan"),
                (61., 38., 112., 16.),
                (9.5, 500, 0),
                MUTED_TEXT,
            );

            for (title, y) in [("Umum", 78.), ("Fitur", 212.)] {
                c.design_text(
                    i18n::tr(title),
                    (20., y, 144., 15.),
                    (9.5, 600, 0),
                    CAPTION_TEXT,
                );
            }
            c.rect(18., 414., 148., 1., 0., BORDER);

            for (page_id, y) in NAV_LAYOUT {
                let (name, _, accent) = PAGES[page_id];
                let b = (12., y, 160., 32.);
                let hovered = self.settings_hover(b);
                let hover = c.hover_amount(b, hovered);
                let active = c.animate_value(b, 2, f32::from(self.page == page_id), motion::STATE);
                let press =
                    c.animate_value(b, 1, f32::from(self.pressed && hovered), motion::PRESS);
                let dy = if s.motion { press * 0.6 } else { 0. };
                let active_fill = motion::mix(0x161b24, accent, 0.14);
                let hover_fill = motion::mix(SIDEBAR, CONTROL, hover * 0.72);
                let row_fill = motion::mix(hover_fill, active_fill, active);
                if active > 0.01 || hover > 0.01 {
                    c.rect(b.0, y + dy, b.2, b.3, 8., row_fill);
                }
                if active > 0.04 {
                    let bar_h = 16. * active;
                    c.rect(
                        b.0 + 1.,
                        y + dy + (b.3 - bar_h) * 0.5,
                        2.5,
                        bar_h,
                        1.25,
                        accent,
                    );
                }
                let icon_tint =
                    motion::mix(motion::mix(NAV_ICON, INK, hover * 0.7), accent, active);
                settings_icons::draw(c, page_id, 23., y + 7. + dy, 18., icon_tint);
                c.design_text(
                    i18n::tr(name),
                    (49., y + 7. + dy, 114., 18.),
                    (11., if self.page == page_id { 600 } else { 500 }, 0),
                    motion::mix(NAV_TEXT, INK, active.max(hover * 0.8)),
                );
                self.hit(12, y as i32, 160, 32, Action::Page(page_id));
            }

            c.design_text(
                &format!("v{}", env!("CARGO_PKG_VERSION")),
                (20., 512., 144., 16.),
                (9.5, 500, 0),
                CAPTION_TEXT,
            );

            let page = self.page.min(PAGES.len() - 1);
            let (title, subtitle, accent) = PAGES[page];
            c.design_text(i18n::tr(title), (X, 20., W, 30.), (22., 700, 0), INK);
            c.design_text(
                i18n::tr(subtitle),
                (X, 55., W, 18.),
                (11., 500, 0),
                MUTED_TEXT,
            );
            c.rect(X, 82., W, 1., 0., BORDER);

            match page {
                0 => {
                    self.settings_card(c, X, 98., W, 148.);
                    let stage = (X + 14., 110., W - 28., 82.);
                    c.rect(stage.0, stage.1, stage.2, stage.3, 9., 0x080a0e);
                    c.outline(stage.0, stage.1, stage.2, stage.3, 9., 0x1e2430);
                    c.rect(stage.0 + 14., stage.1 + 1., stage.2 - 28., 1., 0., 0x262d3b);

                    let nw = 186. + (s.width - 360) as f32 * 0.12
                        - if s.dynamic_island { 28. } else { 0. };
                    let nx = X + (W - nw) / 2.;
                    let py = if s.dynamic_island { 122. } else { 111. };
                    let floating = f32::from(s.dynamic_island);
                    let shape: Vec<_> =
                        layout::contour_styled(nw, 42., 1. - 9. / 14., 37., floating)
                            .into_iter()
                            .map(|(x, y)| (nx + x, py + y))
                            .collect();
                    c.polygon(&shape, render::palette(s.theme)[1]);
                    c.presence_eyes((nx + 12., py, 43., 42.), mascot::EyePose::default());
                    c.design_glass_clock_sized("12:42", (nx + 56., py + 3., nw - 112., 36.), 20.);
                    c.rect(nx + nw - 45., py + 19., 20., 3., 1.5, 0x9aa4b2);

                    c.rect(X + 14., 202., W - 28., 34., 9., 0x0d1016);
                    c.outline(X + 14., 202., W - 28., 34., 9., BORDER);
                    for (i, name) in ["Notch", "Dynamic Island"].into_iter().enumerate() {
                        let active = s.dynamic_island == (i == 1);
                        let seg_w = (W - 36.) * 0.5;
                        let b = (X + 17. + i as f32 * (seg_w + 2.), 205., seg_w, 28.);
                        let dy = self.settings_button(c, b, active, accent);
                        c.design_text(
                            name,
                            (b.0, b.1 + dy, b.2, b.3),
                            (
                                10.5,
                                if active { 600 } else { 500 },
                                render::DESIGN_CENTERED,
                            ),
                            if active { 0xf8fafc } else { MUTED_TEXT },
                        );
                        self.hit(
                            b.0 as i32,
                            b.1 as i32,
                            b.2 as i32,
                            b.3 as i32,
                            Action::Setting(19, if i == 1 { 1 } else { -1 }),
                        );
                    }

                    self.settings_caption(c, i18n::tr("Ukuran panel"), X, 258., W);
                    self.settings_card(c, X, 278., W, 132.);
                    self.settings_divider(c, X, 322., W);
                    self.settings_divider(c, X, 366., W);
                    self.settings_value_row(
                        c,
                        i18n::tr("Lebar panel"),
                        &format!("{} px", s.width),
                        0,
                        20,
                        278,
                    );
                    self.settings_value_row(
                        c,
                        i18n::tr("Lengkung panel"),
                        &format!("{} px", expanded_radius(s) as i32),
                        2,
                        2,
                        322,
                    );
                    self.settings_value_row(
                        c,
                        i18n::tr("Opasitas semua"),
                        &if (0..OPACITY_SURFACES).all(|i| s.opacity_for(i) == s.opacity) {
                            format!("{}%", (s.opacity as f32 / 255. * 100.).round())
                        } else {
                            i18n::tr("Beragam").to_string()
                        },
                        1,
                        13,
                        366,
                    );

                    self.settings_caption(c, i18n::tr("Palet dasar"), X, 422., W);
                    for (i, (name, swatch, shell)) in [
                        ("Titanium", 0x9ea8b5, 0x222529),
                        ("Forest", 0x88a894, 0x252e2c),
                        ("Warm", 0xbea28b, 0x2c2825),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let b = (X + i as f32 * 164., 442., 152., 42.);
                        let selected = s.theme == i;
                        let dy = self.settings_button(c, b, selected, swatch);
                        c.rect(b.0 + 12., b.1 + 11. + dy, 20., 20., 6., shell);
                        c.outline(b.0 + 12., b.1 + 11. + dy, 20., 20., 6., swatch);
                        c.ellipse(b.0 + 17., b.1 + 16. + dy, 10., 10., swatch);
                        c.design_text(
                            name,
                            (b.0 + 40., b.1 + 12. + dy, 102., 18.),
                            (11., if selected { 600 } else { 500 }, 0),
                            if selected { INK } else { 0xc6cedb },
                        );
                        self.hit(
                            b.0 as i32,
                            442,
                            152,
                            42,
                            Action::Setting(3, i as i32 - s.theme as i32),
                        );
                    }
                }
                1 => {
                    self.settings_card(c, X, 98., W, 174.);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Animasi & interaksi"),
                            i18n::tr("Spring, transisi halaman, dan refleksi saat hover."),
                        ),
                        4,
                        s.motion,
                        SWITCH_BLUE,
                        98,
                    );
                    self.settings_divider(c, X, 156., W);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Mulai bersama Windows"),
                            i18n::tr("Horizon tersedia otomatis setelah Anda masuk."),
                        ),
                        5,
                        s.startup,
                        SWITCH_BLUE,
                        156,
                    );
                    self.settings_divider(c, X, 214., W);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Tampil di atas taskbar"),
                            i18n::tr("Semua ukuran menimpa taskbar di tepi atas layar."),
                        ),
                        17,
                        s.taskbar_layout,
                        SWITCH_BLUE,
                        214,
                    );

                    self.settings_caption(c, i18n::tr("Bahasa / Language"), X, 288., W);
                    c.rect(X, 308., W, 40., 10., CARD);
                    c.outline(X, 308., W, 40., 10., BORDER);
                    for (i, name) in ["Bahasa Indonesia", "English"].into_iter().enumerate() {
                        let selected = (s.language == i18n::Language::English) == (i == 1);
                        let seg_w = (W as i32 - 12) / 2;
                        let b = (X as i32 + 4 + i as i32 * (seg_w + 4), 312, seg_w, 32);
                        self.settings_action(
                            c,
                            name,
                            b,
                            Action::Setting(20, if i == 1 { 1 } else { -1 }),
                            selected,
                            accent,
                        );
                    }

                    self.settings_caption(c, i18n::tr("Pintasan"), X, 366., W);
                    self.settings_card(c, X, 386., W, 88.);
                    self.settings_divider(c, X, 430., W);
                    for (i, (desc, keycap)) in [
                        (i18n::tr("Buka / ringkas panel"), "Ctrl + Alt + H"),
                        (i18n::tr("Buka pengaturan"), i18n::tr("Klik kanan panel")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let ry = 386. + i as f32 * 44.;
                        c.design_text(desc, (X + 16., ry + 13., 270., 18.), (11., 500, 0), INK);
                        let cap_w = (c.design_measure(keycap, 180., (10., 600, 0)).0 + 22.)
                            .clamp(92., 164.);
                        let cap_x = X + W - 16. - cap_w;
                        c.rect(cap_x, ry + 10., cap_w, 24., 6., CONTROL);
                        c.outline(cap_x, ry + 10., cap_w, 24., 6., CONTROL_BORDER);
                        c.design_text(
                            keycap,
                            (cap_x, ry + 10., cap_w, 24.),
                            (10., 600, render::DESIGN_CENTERED),
                            0xdbe3ee,
                        );
                    }
                }
                2 => {
                    self.settings_card(c, X, 98., W, 102.);
                    let left = remaining(state);
                    let status_text = if state.running.is_some() {
                        i18n::tr("Sedang fokus")
                    } else if state.focus_left > 0
                        && state.focus_left < u64::from(s.focus_minutes) * 60
                    {
                        i18n::tr("Dijeda")
                    } else {
                        i18n::tr("Siap mulai")
                    };
                    let pill_w = (c.design_measure(status_text, 140., (9.5, 600, 0)).0 + 18.)
                        .clamp(72., 126.);
                    c.rect(
                        X + 18.,
                        114.,
                        pill_w,
                        22.,
                        6.,
                        motion::mix(0x181512, ACCENT_FOCUS, 0.18),
                    );
                    c.outline(
                        X + 18.,
                        114.,
                        pill_w,
                        22.,
                        6.,
                        motion::mix(BORDER, ACCENT_FOCUS, 0.45),
                    );
                    c.design_text(
                        status_text,
                        (X + 18., 114., pill_w, 22.),
                        (9.5, 600, render::DESIGN_CENTERED),
                        0xffb357,
                    );
                    c.design_text(
                        &format!("{:02}:{:02}", left / 60, left % 60),
                        (X + 18., 140., 200., 46.),
                        (34., 700, 0),
                        INK,
                    );

                    c.rect(X + 236., 114., 1., 70., 0., BORDER);
                    let today = Local::now().format("%Y-%m-%d").to_string();
                    let done_sessions =
                        state.data.focus.completed.get(&today).copied().unwrap_or(0);
                    let focus_mins =
                        state.data.focus_history.get(&today).copied().unwrap_or(0) / 60;
                    c.design_text(
                        i18n::tr("Hari ini"),
                        (X + 254., 114., 200., 16.),
                        (10., 600, 0),
                        CAPTION_TEXT,
                    );
                    c.design_text(
                        &done_sessions.to_string(),
                        (X + 254., 136., 96., 28.),
                        (21., 700, 0),
                        INK,
                    );
                    c.design_text(
                        i18n::tr("Sesi selesai"),
                        (X + 254., 167., 104., 16.),
                        (9.5, 500, 0),
                        MUTED_TEXT,
                    );
                    c.design_text(
                        &i18n::format!("{} mnt", "{} min", focus_mins),
                        (X + 364., 136., 104., 28.),
                        (21., 700, 0),
                        INK,
                    );
                    c.design_text(
                        i18n::tr("Total fokus"),
                        (X + 364., 167., 104., 16.),
                        (9.5, 500, 0),
                        MUTED_TEXT,
                    );

                    self.settings_caption(c, i18n::tr("Ritme kerja"), X, 218., W);
                    self.settings_card(c, X, 238., W, 202.);
                    self.settings_value_row(
                        c,
                        i18n::tr("Durasi sesi"),
                        &i18n::format!("{} menit", "{} min", s.focus_minutes),
                        6,
                        5,
                        238,
                    );
                    self.settings_divider(c, X, 284., W);
                    c.design_text(
                        i18n::tr("Durasi cepat"),
                        (X + 16., 295., W - 32., 16.),
                        (10., 600, 0),
                        CAPTION_TEXT,
                    );
                    for (i, minutes) in [5, 15, 25, 50].into_iter().enumerate() {
                        self.settings_action(
                            c,
                            &i18n::format!("{minutes} menit", "{minutes} min"),
                            (X as i32 + 16 + i as i32 * 114, 315, 106, 30),
                            Action::Setting(6, minutes - s.focus_minutes as i32),
                            s.focus_minutes as i32 == minutes,
                            ACCENT_FOCUS,
                        );
                    }
                    self.settings_divider(c, X, 359., W);
                    c.design_text(
                        i18n::tr("Jeda setelah sesi"),
                        (X + 16., 370., W - 32., 16.),
                        (10., 600, 0),
                        CAPTION_TEXT,
                    );
                    for (i, minutes) in [3_u32, 5, 10].into_iter().enumerate() {
                        self.settings_action(
                            c,
                            &i18n::format!("{minutes} menit", "{minutes} min"),
                            (X as i32 + 16 + i as i32 * 152, 390, 144, 30),
                            Action::SetBreakMinutes(minutes),
                            s.focus_break_minutes == minutes,
                            ACCENT_FOCUS,
                        );
                    }
                    c.design_text(
                        i18n::tr("Waktu sesi berjalan tetap dipertahankan."),
                        (X + 2., 454., W, 16.),
                        (10., 500, 0),
                        MUTED_TEXT,
                    );
                }
                3 => {
                    let cups = s.water_goal.div_ceil(s.cup.max(1));
                    self.settings_caption(c, i18n::tr("Target hidrasi"), X, 98., 240.);
                    c.design_text(
                        &i18n::format!("≈ {} gelas / hari", "≈ {} cups / day", cups),
                        (X + 240., 98., W - 242., 16.),
                        (10., 600, 4),
                        ACCENT_WATER,
                    );
                    self.settings_card(c, X, 118., W, 88.);
                    self.settings_value_row(
                        c,
                        i18n::tr("Target harian"),
                        &format!("{} ml", s.water_goal),
                        7,
                        250,
                        118,
                    );
                    self.settings_divider(c, X, 162., W);
                    self.settings_value_row(
                        c,
                        i18n::tr("Ukuran gelas"),
                        &format!("{} ml", s.cup),
                        8,
                        50,
                        162,
                    );

                    self.settings_caption(c, i18n::tr("Jadwal pengingat"), X, 224., W);
                    self.settings_card(c, X, 244., W, 190.);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Pengingat minum"),
                            i18n::tr("Jadwal melewati tengah malam tetap didukung."),
                        ),
                        11,
                        s.water_enabled,
                        SWITCH_WATER,
                        244,
                    );
                    for y in [302., 346., 390.] {
                        self.settings_divider(c, X, y, W);
                    }
                    self.settings_value_row(
                        c,
                        i18n::tr("Interval minum"),
                        &i18n::format!("{} menit", "{} min", s.water_interval),
                        9,
                        1,
                        302,
                    );
                    self.settings_value_row(
                        c,
                        i18n::tr("Jam mulai"),
                        &format!("{:02}:00", s.water_start_hour),
                        12,
                        1,
                        346,
                    );
                    self.settings_value_row(
                        c,
                        i18n::tr("Jam selesai"),
                        &format!("{:02}:00", s.water_end_hour),
                        13,
                        1,
                        390,
                    );
                }
                4 => {
                    self.settings_card(c, X, 98., W, 174.);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Warna dari sampul"),
                            i18n::tr("Palet dan glow mengikuti warna cover lagu."),
                        ),
                        15,
                        s.album_colors,
                        SWITCH_MUSIC,
                        98,
                    );
                    self.settings_divider(c, X, 156., W);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Lirik sinkron"),
                            i18n::tr("Karaoke serta lirik berjalan di panel kecil/sedang."),
                        ),
                        16,
                        s.show_lyrics,
                        SWITCH_MUSIC,
                        156,
                    );
                    self.settings_divider(c, X, 214., W);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Cover cadangan (Apple)"),
                            i18n::tr("Judul dan artis dikirim saat cover Windows kosong."),
                        ),
                        18,
                        s.cover_fallback,
                        SWITCH_MUSIC,
                        214,
                    );

                    self.settings_caption(c, i18n::tr("Sumber konten"), X, 290., W);
                    self.settings_card(c, X, 310., W, 126.);
                    self.settings_kv_row(
                        c,
                        i18n::tr("Kontrol media"),
                        i18n::tr("Sesi media Windows"),
                        310.,
                    );
                    self.settings_divider(c, X, 352., W);
                    self.settings_kv_row(c, i18n::tr("Lirik sinkron"), "LRCLIB", 352.);
                    self.settings_divider(c, X, 394., W);
                    self.settings_kv_row(c, i18n::tr("Cover cadangan"), "Apple Music", 394.);
                }
                5 => {
                    self.settings_card(c, X, 98., W, 104.);
                    self.settings_switch_row(
                        c,
                        (
                            i18n::tr("Suara pengingat"),
                            i18n::tr("Untuk fokus, tugas, kalender, dan minum air."),
                        ),
                        10,
                        s.sound,
                        SWITCH_NOTIFY,
                        98,
                    );
                    self.settings_divider(c, X, 156., W);
                    self.settings_value_row(
                        c,
                        i18n::tr("Sebelum acara"),
                        &i18n::format!("{} menit", "{} min", s.event_lead_minutes),
                        14,
                        1,
                        156,
                    );

                    self.settings_caption(c, i18n::tr("Uji nada"), X, 220., W);
                    self.settings_card(c, X, 240., W, 74.);
                    c.design_text(
                        i18n::tr("Dengarkan nada pengingat"),
                        (X + 16., 256., 296., 18.),
                        (11.5, 600, 0),
                        INK,
                    );
                    c.design_text(
                        i18n::tr("Mengikuti volume dan perangkat audio Windows."),
                        (X + 16., 277., 296., 16.),
                        (10., 500, 0),
                        MUTED_TEXT,
                    );
                    if s.sound {
                        self.settings_action(
                            c,
                            i18n::tr("Putar nada uji"),
                            (X as i32 + W as i32 - 144, 260, 128, 34),
                            Action::TestSound,
                            true,
                            ACCENT_NOTIFY,
                        );
                    } else {
                        c.rect(X + W - 144., 262., 128., 30., 8., CONTROL);
                        c.outline(X + W - 144., 262., 128., 30., 8., BORDER);
                        c.design_text(
                            i18n::tr("Suara nonaktif"),
                            (X + W - 144., 262., 128., 30.),
                            (10., 500, render::DESIGN_CENTERED),
                            CAPTION_TEXT,
                        );
                    }
                }
                6 => {
                    let col_w = 234.;
                    let right = X + col_w + 12.;
                    let row_h = 44.;
                    self.settings_caption(c, i18n::tr("Halaman"), X, 98., col_w);
                    self.settings_card(c, X, 118., col_w, 8. * row_h);
                    self.settings_caption(c, i18n::tr("Mode panel"), right, 98., col_w);
                    self.settings_card(c, right, 118., col_w, 3. * row_h);

                    for (surface, row, col_x, name) in [
                        (0, 0, X, "Musik"),
                        (MONITOR_OPACITY, 1, X, "Monitor"),
                        (ASSISTANT_OPACITY, 2, X, "Asisten"),
                        (4, 3, X, "Tugas"),
                        (1, 4, X, "Fokus"),
                        (5, 5, X, "Berkas"),
                        (2, 6, X, "Kalender"),
                        (3, 7, X, "Air"),
                        (6, 0, right, "Idle kecil"),
                        (7, 1, right, "Idle sedang"),
                        (8, 2, right, "Pengaturan"),
                    ] {
                        let y = 118. + row as f32 * row_h;
                        if row > 0 {
                            self.settings_divider(c, col_x, y, col_w);
                        }
                        c.design_text(
                            i18n::tr(name),
                            (col_x + 12., y + 13., 96., 18.),
                            (11., 600, 0),
                            INK,
                        );
                        self.settings_stepper(
                            c,
                            (col_x + 114., y + 7., 108., 30.),
                            &format!(
                                "{}%",
                                (f32::from(s.opacity_for(surface)) / 255. * 100.).round()
                            ),
                            OPACITY_SETTING_START + surface,
                            13,
                        );
                    }

                    let all_full =
                        s.opacity == 255 && (0..OPACITY_SURFACES).all(|i| s.opacity_for(i) == 255);
                    self.settings_caption(c, i18n::tr("Atur ulang"), right, 268., col_w);
                    self.settings_card(c, right, 288., col_w, 96.);
                    c.design_text(
                        if all_full {
                            i18n::tr("Semua permukaan berada di 100%.")
                        } else {
                            i18n::tr("Opasitas khusus sedang aktif.")
                        },
                        (right + 14., 302., col_w - 28., 28.),
                        (10., 500, 3),
                        MUTED_TEXT,
                    );
                    self.settings_action(
                        c,
                        i18n::tr("Kembalikan ke 100%"),
                        (right as i32 + 14, 340, col_w as i32 - 28, 32),
                        Action::Setting(1, 255),
                        !all_full,
                        ACCENT_SLATE,
                    );
                }
                assistant::SETTINGS_PAGE => self.draw_assistant_settings(c, s),
                _ => {
                    self.settings_card(c, X, 98., W, 96.);
                    c.rect(X + 16., 114., 64., 64., 16., 0x090b0f);
                    c.outline(X + 16., 114., 64., 64., 16., 0x252c38);
                    self.draw_companion(c, (X + 25., 120., 56., 52.), false);
                    c.design_text("Horizon", (X + 96., 116., 120., 28.), (20., 700, 0), INK);
                    let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
                    c.rect(X + 188., 121., 54., 20., 6., CONTROL);
                    c.outline(X + 188., 121., 54., 20., 6., CONTROL_BORDER);
                    c.design_text(
                        &ver,
                        (X + 188., 121., 54., 20.),
                        (9.5, 600, render::DESIGN_CENTERED),
                        ACCENT_SLATE,
                    );
                    c.design_text(
                        i18n::tr("Ruang ringkas untuk ritme hari Anda."),
                        (X + 96., 149., 360., 18.),
                        (11., 500, 0),
                        MUTED_TEXT,
                    );

                    self.settings_caption(c, i18n::tr("Informasi lokal"), X, 212., W);
                    self.settings_card(c, X, 232., W, 126.);
                    self.settings_kv_row(
                        c,
                        i18n::tr("Penyimpanan"),
                        i18n::tr("Lokal di perangkat ini"),
                        232.,
                    );
                    self.settings_divider(c, X, 274., W);
                    self.settings_kv_row(
                        c,
                        i18n::tr("Kontrol media"),
                        i18n::tr("Sesi media Windows"),
                        274.,
                    );
                    self.settings_divider(c, X, 316., W);
                    self.settings_kv_row(c, i18n::tr("Layanan lirik"), "LRCLIB", 316.);

                    self.settings_danger_action(
                        c,
                        i18n::tr("Keluar dari Horizon"),
                        (X as i32, 378, 184, 38),
                        Action::Exit,
                    );
                }
            }

            c.rect(X, 496., W, 1., 0., BORDER);
            let failed = state.status.contains("belum") || state.status.contains("gagal");
            let footer = if failed {
                state.status.as_str()
            } else {
                i18n::tr("Perubahan tersimpan otomatis di perangkat ini.")
            };
            c.design_text(
                &i18n::message(footer),
                (X + 2., 512., W - 4., 18.),
                (10., 500, 0),
                if failed { DANGER_INK } else { MUTED_TEXT },
            );
        }
    }
}
