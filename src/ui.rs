use crate::{
    editor::{
        Act::{self, *},
        Editor,
    },
    fx,
};
use std::{collections::HashMap, ptr::null_mut, sync::atomic::Ordering::Relaxed};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub fn time(f: u64) -> String {
    let t = f / 48;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        t / 3600000,
        t / 60000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}
#[derive(Clone, Copy)]
pub struct Hit(pub Act, pub i32, pub i32, pub i32, pub i32);
impl Hit {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.1 && x < self.1 + self.3 && y >= self.2 && y < self.2 + self.4
    }
}
pub struct Canvas {
    pub dc: HDC,
    pub hits: Vec<Hit>,
    pub hover: Option<Act>,
    pub motion: f32,
    fonts: HashMap<i32, HFONT>,
    bg: u32,
    panel: u32,
    cell: u32,
    txt: u32,
    dim: u32,
    line: u32,
}
pub fn sidebar_width(w: i32) -> i32 {
    (w / 5).clamp(228, 340)
}
pub fn effect_rows(h: i32) -> usize {
    ((h - 469) / 52).max(1) as usize
}
fn blend(a: u32, b: u32, t: f32) -> u32 {
    [0, 8, 16]
        .iter()
        .map(|&s| {
            let v = ((a >> s) & 255u32) as f32;
            let end = ((b >> s) & 255u32) as f32;
            ((v + (end - v) * t) as u32) << s
        })
        .sum()
}
const PURPLE: u32 = 0x6641ec;
impl Drop for Canvas {
    fn drop(&mut self) {
        for f in self.fonts.values() {
            unsafe {
                DeleteObject(*f);
            }
        }
    }
}
impl Canvas {
    pub fn new(dc: HDC, hover: Option<Act>, light: bool) -> Self {
        let [bg, panel, cell, txt, dim, line] = if light {
            [0xf2f4fc, 0xffffff, 0xe6eafa, 0x151d3c, 0x465482, 0xd3dbf2]
        } else {
            [0x0b1020, 0x131b30, 0x202c47, 0xf0f4ff, 0xa7b3d4, 0x29354d]
        };
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        Self {
            dc,
            hover,
            motion: 1.,
            hits: vec![],
            fonts: HashMap::new(),
            bg,
            panel,
            cell,
            txt,
            dim,
            line,
        }
    }
    fn pixels(&self, x: i32, y: i32, w: i32, h: i32, buf: &[u32]) {
        if w <= 0 || h <= 0 || buf.len() != w as usize * h as usize {
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            StretchDIBits(
                self.dc,
                x,
                y,
                w,
                h,
                0,
                0,
                w,
                h,
                buf.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            SetDCBrushColor(self.dc, rgb(c));
            let b = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            let p = SelectObject(self.dc, GetStockObject(NULL_PEN));
            if r > 0 {
                RoundRect(self.dc, x, y, x + w + 1, y + h + 1, r, r);
            } else {
                PatBlt(self.dc, x, y, w, h, PATCOPY);
            }
            SelectObject(self.dc, b);
            SelectObject(self.dc, p);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn label(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, size: i32, c: u32, left: bool) {
        let icon = s.starts_with('\u{e000}')
            || s.chars()
                .next()
                .is_some_and(|c| ('\u{e001}'..='\u{f8ff}').contains(&c));
        let fa = s.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c));
        let key = if icon {
            -size
        } else if fa {
            size + 100
        } else {
            size
        };
        unsafe {
            let f = *self.fonts.entry(key).or_insert_with(|| {
                CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    if size >= 17 && !icon && !fa { 600 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide(if icon {
                        "Segoe MDL2 Assets"
                    } else if fa {
                        "Tahoma"
                    } else if size >= 17 {
                        "Segoe UI Semibold"
                    } else {
                        "Segoe UI"
                    })
                    .as_ptr(),
                )
            });
            let old = SelectObject(self.dc, f);
            SetTextColor(self.dc, rgb(c));
            let mut rect = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            let text = wide(s);
            DrawTextW(
                self.dc,
                text.as_ptr(),
                -1,
                &mut rect,
                DT_END_ELLIPSIS
                    | DT_NOPREFIX
                    | DT_SINGLELINE
                    | DT_VCENTER
                    | if left && fa {
                        DT_RIGHT | DT_RTLREADING
                    } else if left {
                        DT_LEFT
                    } else {
                        DT_CENTER
                    },
            );
            SelectObject(self.dc, old);
        }
    }
    fn btn(&mut self, b: Hit, s: &str, active: bool) {
        let Hit(a, x, y, w, h) = b;
        self.hits.push(b);
        let hot = self.hover == Some(a);
        let color = if hot {
            blend(
                if active { PURPLE } else { self.cell },
                0x7455ee,
                self.motion,
            )
        } else if active {
            PURPLE
        } else {
            self.cell
        };
        let rise = if hot { (self.motion * 2.) as i32 } else { 0 };
        let y = y - rise;
        self.rect(
            x,
            y + 2,
            w,
            h,
            17,
            if active || hot { 0x423697 } else { self.line },
        );
        self.rect(x, y, w, h, 17, color);
        if a == Open && s.starts_with('\u{e8b7}') {
            let cx = x + w / 2;
            let cy = y + h / 2;
            let fg = if hot { 0xffffff } else { self.txt };
            self.rect(cx - 13, cy - 10, 12, 8, 4, fg);
            self.rect(cx - 13, cy - 7, 26, 17, 5, fg);
            self.rect(cx - 12, cy - 4, 24, 2, 0, color);
            return;
        }
        let glyph = s.chars().count() == 1;
        self.label(
            x,
            y,
            w,
            h,
            s,
            if glyph {
                if h >= 46 {
                    26
                } else {
                    20
                }
            } else if w >= 100 {
                17
            } else {
                15
            },
            if a == Record {
                0xff474e
            } else if hot || active {
                0xffffff
            } else {
                self.txt
            },
            false,
        );
    }
    fn slider(&mut self, h: Hit, x: f32) {
        let Hit(_, l, y, w, b) = h;
        self.hits.push(h);
        let a = (x * w as f32) as i32;
        let y = y + b / 2;
        self.rect(l, y - 2, w, 5, 5, self.line);
        self.rect(l, y - 2, a, 5, 5, 0xa575ff);
        self.rect(l + a - 6, y - 6, 13, 13, 13, 0xc3cfff);
    }
    // Update only the transport, meters and playhead between full paints.
    pub fn transport(&mut self, e: &Editor, w: i32, h: i32) -> Option<i32> {
        let x = 56 + 11 * ((w - 427) / 11).clamp(39, 68);
        self.rect(x, 64, 142, 46, 16, self.bg);
        self.label(x, 64, 142, 46, &time(e.pos()), 19, self.txt, false);
        let height = h - 406;
        for j in 0..2 {
            let x = w - 90 + j * 21;
            self.rect(x, 220, 13, height, 0, self.bg);
            let start = (-20. * e.meters[j as usize].log10()).clamp(0., 60.) as i32;
            for (a, b, c) in [(0, 3, 0xff454c), (3, 12, 0xffd631), (12, 60, 0x29da89)] {
                let y = start.max(a) * height / 60;
                self.rect(x, 220 + y, 13, b * height / 60 - y, 0, c);
            }
        }
        let pos = e.pos();
        if pos < e.start || pos > e.start + e.span || e.span == 0 || e.fx.is_some() {
            return None;
        }
        let left = sidebar_width(w) + 13;
        let x = left + ((pos - e.start) * (w - 126 - left).max(0) as u64 / e.span) as i32;
        self.rect(x, 220, 2, height + 10, 0, 0xc653ff);
        for i in 0..9 {
            self.rect(x - 8 + i, 210 + i, 18 - i * 2, 1, 0, 0xc653ff);
        }
        Some(x)
    }
    pub fn draw(&mut self, e: &Editor, w: i32, h: i32, icon: HICON) {
        let tr = |en, fa| e.tr(en, fa);
        let l = sidebar_width(w);
        let right = w - 113;
        let ww = right - l;
        self.rect(0, 0, w, h, 0, self.bg);
        unsafe {
            DrawIconEx(self.dc, 17, 7, icon, 36, 36, 0, null_mut(), DI_NORMAL);
        }
        self.label(63, 0, 150, 49, "Voice Editor", 22, self.txt, true);
        for (i, s) in [
            tr("File", "فایل"),
            tr("Edit", "ویرایش"),
            tr("View", "نمایش"),
            tr("Effects", "افکت‌ها"),
            tr("Mix", "میکس"),
            tr("Help", "راهنما"),
        ]
        .iter()
        .enumerate()
        {
            let x = 211 + 76 * i as i32;
            let a = Menu(i);
            self.hits.push(Hit(a, x, 5, 74, 40));
            if self.hover == Some(a) {
                self.rect(x, 5, 74, 40, 12, self.cell)
            }
            self.label(x, 5, 74, 40, s, 16, self.dim, false);
        }
        self.btn(Hit(Lang, w - 136, 5, 65, 39), tr("فارسی", "EN"), false);
        self.btn(Hit(Theme, w - 62, 5, 48, 39), "", false);
        self.rect(12, 51, w - 24, 72, 24, self.panel);
        let mut x = 24;
        let bw = ((w - 427) / 11).clamp(39, 68);
        for (i, (a, s)) in [
            (Open, "\u{e8b7}"),
            (Save, ""),
            (Play, ""),
            (Pause, ""),
            (Stop, ""),
            (Record, ""),
            (Cut, ""),
            (Copy, ""),
            (Paste, ""),
            (Undo, ""),
            (Redo, ""),
        ]
        .into_iter()
        .enumerate()
        {
            if [2, 6, 9].contains(&i) {
                x += 9
            }
            self.btn(
                Hit(a, x, 59, bw - 5, 56),
                s,
                match a {
                    Play => e.playing && !e.recording && !e.state.pause.load(Relaxed),
                    Pause => e.playing && e.state.pause.load(Relaxed),
                    Record => e.recording,
                    _ => false,
                },
            );
            x += bw;
        }
        x += 5;
        self.rect(x, 64, 142, 46, 16, self.bg);
        self.label(x, 64, 142, 46, &time(e.pos()), 19, self.txt, false);
        self.label(x + 148, 64, 31, 46, "", 17, self.dim, false);
        self.slider(
            Hit(Volume, x + 185, 65, w - 335 - x, 44),
            e.state.volume.load(Relaxed) as f32 / 100.,
        );
        self.btn(
            Hit(Export, w - 130, 59, 105, 56),
            tr("↑  Export", "خروجی"),
            true,
        );
        self.rect(12, 136, l - 23, 210, 26, self.panel);
        self.label(
            28,
            140,
            l - 146,
            49,
            tr("Files", "فایل‌ها"),
            21,
            self.txt,
            true,
        );
        for (x, d, s) in [(l - 108, -1, ""), (l - 63, 1, "")] {
            self.btn(Hit(Files(d), x, 144, 40, 40), s, false)
        }
        if e.p.is_empty() {
            self.btn(
                Hit(Open, 24, 201, l - 47, 54),
                tr("+  Open audio", "باز کردن صدا"),
                false,
            );
            self.btn(
                Hit(AddMusic, 24, 266, l - 47, 54),
                tr("+  Background", "افزودن پس‌زمینه"),
                false,
            );
        }
        for (r, (j, t)) in e.p.iter().enumerate().skip(e.files).take(3).enumerate() {
            let y = 192 + 50 * r as i32;
            let act = Track(j);
            let active = e.idx == j;
            self.hits.push(Hit(act, 21, y, l - 41, 46));
            let hot = self.hover == Some(act);
            let fill = if active { 0x5341b6 } else { self.cell };
            self.rect(
                21,
                y,
                l - 41,
                46,
                16,
                if hot {
                    blend(fill, 0x6451d8, self.motion)
                } else {
                    fill
                },
            );
            let c = if hot || active { 0xffffff } else { self.txt };
            self.label(
                26,
                y,
                36,
                46,
                if t.mute {
                    ""
                } else if t.background {
                    ""
                } else {
                    ""
                },
                21,
                c,
                false,
            );
            self.label(66, y, l - 99, 46, &t.name, 17, c, true);
            if t.background {
                self.rect(21, y + 9, 4, 28, 4, 0x36dbd9)
            }
        }
        self.rect(12, 356, l - 23, h - 413, 26, self.panel);
        self.label(
            28,
            360,
            l - 146,
            47,
            tr("Effects", "افکت‌ها"),
            21,
            self.txt,
            true,
        );
        for (x, d, s) in [(l - 108, -3, ""), (l - 63, 3, "")] {
            self.btn(Hit(Scroll(d), x, 362, 40, 40), s, false)
        }
        let count = effect_rows(h);
        let offset = e.scroll.min(fx::NAMES.len().saturating_sub(count));
        for (r, (j, (en, fa))) in fx::NAMES
            .iter()
            .enumerate()
            .skip(offset)
            .take(count)
            .enumerate()
        {
            let y = 411 + 52 * r as i32;
            let a = Effect(j);
            let hot = self.hover == Some(a);
            let active = e.fx == Some(j);
            let shade = if active { 0x5d44cd } else { self.cell };
            let color = if hot {
                blend(shade, 0x5541c3, self.motion)
            } else {
                shade
            };
            self.hits.push(Hit(a, 21, y, l - 43, 47));
            self.rect(21, y, l - 43, 47, 18, color);
            let fg = if active || hot { 0xffffff } else { self.txt };
            let accent = [0x57c7ff, 0xb599ff, 0x6ce1ca, 0xfbaf73][j % 4];
            self.rect(28, y + 6, 35, 35, 13, blend(0x171731, accent, 0.17));
            let glyph = [
                "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "",
                "", "", "", "", "",
            ][j];
            if matches!(j, 0 | 2 | 3 | 9 | 11 | 14 | 20) {
                for k in 0..5 {
                    let bar = 5 + ((k * 7 + j as i32 * 5) % 18);
                    self.rect(34 + 5 * k, y + 23 - bar / 2, 3, bar, 3, accent)
                }
            } else {
                self.label(28, y + 6, 35, 35, glyph, 18, accent, false)
            }
            let shift = if hot { (4. * self.motion) as i32 } else { 0 };
            self.label(
                73 + shift,
                y,
                l - 103 - shift,
                47,
                tr(en, fa),
                if l >= 260 { 18 } else { 16 },
                fg,
                true,
            );
        }
        if count < fx::NAMES.len() {
            let track = count as i32 * 52;
            let length = fx::NAMES.len() as i32;
            self.rect(
                l - 18,
                411 + offset as i32 * track / length,
                3,
                (track * count as i32 / length).max(12),
                3,
                0x856afe,
            )
        }
        let name =
            e.p.get(e.idx)
                .map_or(tr("Open audio", "باز کردن صدا"), |t| &t.name);
        self.rect(l, 137, 222, 44, 16, 0x322d74);
        self.label(l + 13, 137, 167, 42, name, 16, 0xffffff, true);
        self.btn(
            Hit(
                if e.p.is_empty() { Open } else { Close },
                l + 182,
                143,
                32,
                31,
            ),
            if e.p.is_empty() { "+" } else { "×" },
            false,
        );
        if !e.p.is_empty() {
            self.btn(Hit(Open, l + 229, 139, 43, 38), "+", false)
        }
        let space = right - l - 283;
        let part = (space / 3).min(158);
        self.btn(
            Hit(AddMusic, right - 3 * part, 138, part - 6, 40),
            tr("+ Music", "+ موسیقی"),
            false,
        );
        self.btn(
            Hit(Listen, right - 2 * part, 138, part - 6, 40),
            tr("Play mix", "پخش میکس"),
            e.mix && e.playing,
        );
        self.btn(
            Hit(Mix, right - part, 138, part, 40),
            tr("Export mix", "خروجی میکس"),
            true,
        );
        let top = 220;
        let bot = h - 176;
        let ht = bot - top;
        self.rect(l, 181, ww, bot - 179, 16, self.line);
        self.rect(l + 1, 182, ww - 2, bot - 181, 16, self.bg);
        let left = l + 13;
        let width = ww - 26;
        let n = e.span.max(1);
        for i in 0..=50 {
            let x = left + i * width / 50;
            self.rect(
                x,
                top - if i % 5 == 0 { 10 } else { 5 },
                1,
                if i % 5 == 0 { ht + 10 } else { 5 },
                0,
                self.line,
            );
            if i % (if width < 800 { 10 } else { 5 }) == 0 {
                let t = time(e.start + n * i as u64 / 50);
                self.label(
                    (x - 34).clamp(l, right - 70),
                    183,
                    69,
                    24,
                    if n < 480000 {
                        &t[t.len() - 9..]
                    } else {
                        &t[..t.len() - 4]
                    },
                    13,
                    self.dim,
                    false,
                );
            }
        }
        let px = |f: u64| left + (f.saturating_sub(e.start).min(n) * width as u64 / n) as i32;
        let (a, b) = (px(e.a), px(e.b));
        if b > a {
            self.rect(
                a,
                top,
                b - a,
                ht,
                0,
                if e.light { 0xc6deff } else { 0x15365b },
            );
        }
        self.hits.push(Hit(Wave, left, top, width, ht));
        if e.len() == 0 {
            self.label(
                left,
                top,
                width,
                ht,
                tr(
                    "Drop audio here   ·   Ctrl + O",
                    "فایل صوتی را اینجا رها کنید",
                ),
                22,
                self.dim,
                false,
            );
            self.hits.push(Hit(Open, left, top, width, ht));
        } else if width > 0 && ht > 0 {
            let w = width as usize;
            let height = ht as usize;
            let mut buf = vec![self.bg; w * height];
            for x in 0..w {
                let sel = (left + x as i32) >= a && (left + x as i32) < b;
                let bg = if sel {
                    if e.light {
                        0xc6deff
                    } else {
                        0x15365b
                    }
                } else if x * 10 % w < 10 {
                    self.line
                } else {
                    self.bg
                };
                if e.spec && !e.view.spectrum.is_empty() {
                    let col = &e.view.spectrum[x * e.view.spectrum.len() / w];
                    for y in 0..height {
                        let v = col[63 - y * 64 / height] as u32;
                        buf[y * w + x] = (v.saturating_sub(65) * 2).min(255) * 65536
                            + (v.saturating_sub(132) * 2).min(255) * 256
                            + (v * 2).min(255);
                    }
                } else {
                    for y in 0..height {
                        buf[y * w + x] = bg
                    }
                    let peaks = &e.view.peaks;
                    let n = peaks.len();
                    for ch in 0..2 {
                        let amp = peaks[x * n / w..((x + 1) * n).div_ceil(w)]
                            .iter()
                            .map(|p| p[ch])
                            .fold(0f32, f32::max);
                        let mid = height * (2 * ch + 1) / 4;
                        let amp = (amp.min(1.) * height as f32 * 0.24) as usize;
                        for y in mid - amp..=mid + amp {
                            let t = y.abs_diff(mid) * 42 / (amp + 1);
                            buf[y * w + x] = if sel {
                                0x57b8ff - t as u32 * 0x010100
                            } else {
                                0x866bff - t as u32 * 0x010100
                            };
                        }
                    }
                }
            }
            self.pixels(left, top, width, ht, &buf);
        }
        if b > a {
            for x in [a, b] {
                self.rect(x, top, 1, ht, 0, 0x409aff);
                self.rect(x - 4, top - 5, 9, 12, 5, 0xddecff)
            }
        }
        if !e.playing && e.pos() >= e.start && e.pos() <= e.start + n {
            let x = px(e.pos());
            self.rect(x, top, 2, ht, 0, 0xc653ff);
            for i in 0..9 {
                self.rect(x - 8 + i, top - 10 + i, 18 - i * 2, 1, 0, 0xc653ff);
            }
        }
        self.rect(right + 10, 136, 91, bot - 134, 20, self.panel);
        for j in 0..2 {
            let x = right + 23 + j * 21;
            self.label(
                x - 4,
                167,
                22,
                32,
                if j == 0 { "L" } else { "R" },
                16,
                self.dim,
                false,
            );
            self.rect(x, top, 13, ht - 10, 6, self.bg);
            let db = 20. * (e.meters[j as usize]).log10();
            for k in 0..60 {
                let y = top + k * (ht - 10) / 60;
                if db >= -(k as f32) {
                    self.rect(
                        x,
                        y,
                        13,
                        (ht - 10) / 60,
                        0,
                        if k < 3 {
                            0xff454c
                        } else if k < 12 {
                            0xffd631
                        } else {
                            0x29da89
                        },
                    )
                }
                if j == 1 && k % 6 == 0 {
                    self.label(
                        x + 15,
                        y - 10,
                        37,
                        20,
                        &format!("{}", -k),
                        13,
                        self.dim,
                        false,
                    );
                }
            }
        }
        if let Some(t) = e.p.get(e.idx) {
            self.label(l, bot + 5, 61, 36, tr("Mix", "میکس"), 15, self.dim, false);
            self.slider(Hit(Gain, l + 65, bot + 8, 108, 32), t.gain / 2.);
            self.label(
                l + 180,
                bot + 5,
                58,
                36,
                &format!("{:.0}%", 100. * t.gain),
                15,
                self.txt,
                false,
            );
            self.btn(
                Hit(Mute, l + 243, bot + 6, 76, 33),
                tr("Mute", "بی‌صدا"),
                t.mute,
            );
            self.btn(Hit(Offset(-1), l + 330, bot + 6, 35, 33), "−", false);
            self.label(
                l + 366,
                bot + 5,
                92,
                36,
                &format!("+{:.1} s", t.offset as f64 / 48000.),
                15,
                self.txt,
                false,
            );
            self.btn(Hit(Offset(1), l + 460, bot + 6, 35, 33), "+", false);
            let part = ((w - l - 530) / 2).min(174);
            self.btn(
                Hit(Background, l + 505, bot + 5, part, 35),
                tr("Background", "پس‌زمینه"),
                t.background,
            );
            if t.background {
                self.btn(
                    Hit(Duck, l + 514 + part, bot + 5, part, 35),
                    tr("Auto duck", "کاهش خودکار"),
                    t.duck,
                );
            }
        }
        self.rect(l, h - 130, w - l - 12, 70, 20, self.panel);
        for (i, (a, s)) in [(In, ""), (Out, ""), (Fit, "")].into_iter().enumerate() {
            self.btn(Hit(a, l + 8 + i as i32 * 50, h - 120, 46, 50), s, false)
        }
        let x = l + 162;
        let size = w - x - 82;
        self.rect(x, h - 116, size, 42, 12, self.bg);
        if size > 0 && !e.view.overview.is_empty() {
            let n = size as usize;
            let mut buf = vec![self.bg; n * 40];
            for j in 0..n {
                let p = e.view.overview[j * e.view.overview.len() / n];
                let a = (p[0].max(p[1]).min(1.) * 19.) as usize;
                for y in 20 - a..=20 + a {
                    buf[y * n + j] = 0x645fc8
                }
            }
            self.pixels(x, h - 115, size, 40, &buf);
        }
        let d = e.len().max(1);
        let a = x + (e.start * size as u64 / d) as i32;
        let b = (e.span * size as u64 / d) as i32;
        for y in [h - 116, h - 76] {
            self.rect(a, y, b, 2, 0, 0xbb6afa)
        }
        self.hits.push(Hit(Overview, x, h - 116, size, 42));
        self.btn(Hit(Spec, w - 72, h - 120, 50, 50), "", e.spec);
        self.rect(12, h - 48, w - 24, 40, 15, self.panel);
        let hint = self.hover.and_then(|a| {
            if let Some(msg) = e.unavailable(a) {
                return Some(msg);
            }
            Some(match a {
                Open => tr("Open audio  ·  Ctrl+O", "باز کردن صدا  ·  Ctrl+O"),
                Save => tr("Save project  ·  Ctrl+S", "ذخیره پروژه  ·  Ctrl+S"),
                Play => tr("Play track  ·  Space", "پخش ترک  ·  Space"),
                Pause => tr("Pause / resume  ·  Space", "مکث یا ادامه  ·  Space"),
                Stop => tr("Stop  ·  Esc", "توقف  ·  Esc"),
                Record => tr("Record  ·  R", "ضبط  ·  R"),
                Cut => tr("Cut  ·  Ctrl+X", "برش  ·  Ctrl+X"),
                Copy => tr("Copy  ·  Ctrl+C", "کپی  ·  Ctrl+C"),
                Paste => tr("Paste  ·  Ctrl+V", "چسباندن  ·  Ctrl+V"),
                Undo => tr("Undo  ·  Ctrl+Z", "واگرد  ·  Ctrl+Z"),
                Redo => tr("Redo  ·  Ctrl+Y", "بازانجام  ·  Ctrl+Y"),
                AddMusic => tr(
                    "Add background music  ·  Ctrl+B",
                    "افزودن موسیقی پس‌زمینه  ·  Ctrl+B",
                ),
                Background => tr(
                    "Switch between voice and background",
                    "تغییر نقش ترک به صدای اصلی یا پس‌زمینه",
                ),
                Duck => tr(
                    "Lower the music during speech",
                    "کاهش خودکار موسیقی هنگام صحبت",
                ),
                Export => tr("Export this track only", "خروجی فقط از ترک انتخابی"),
                Mix => tr("Export all audible tracks", "خروجی از همه ترک‌های فعال"),
                Spec => tr("Spectrum / waveform  ·  S", "طیف یا موج  ·  S"),
                _ => return None,
            })
        });
        let status = if e.busy {
            tr("Processing…", "در حال پردازش…")
        } else if let Some(hint) = hint {
            hint
        } else if !e.status.is_empty() {
            &e.status
        } else if e.analyzing {
            tr("Analyzing…", "تحلیل صدا…")
        } else {
            "Stereo    |    48,000 Hz    |    32-bit float"
        };
        self.label(27, h - 48, w - 573, 40, status, 15, self.dim, true);
        self.label(
            w - 540,
            h - 48,
            514,
            40,
            &format!(
                "{}   {} – {}     |     {}   {}",
                tr("Selection", "انتخاب"),
                time(e.a),
                time(e.b),
                tr("Duration", "مدت"),
                time(e.len())
            ),
            15,
            self.dim,
            false,
        );
        if let Some(j) = e.fx {
            let x = l + 18;
            let y = top + 5;
            let (en, fa) = fx::NAMES[j];
            let extra = if j == 1 { 99 } else { 0 };
            self.hits.push(Hit(Panel, x - 1, y - 1, 404, 184 + extra));
            self.rect(x - 1, y - 1, 404, 184 + extra, 21, 0x8866ff);
            self.rect(x, y, 402, 182 + extra, 20, self.panel);
            self.label(x + 16, y + 5, 255, 37, tr(en, fa), 19, self.txt, true);
            self.btn(Hit(Cancel, x + 355, y + 7, 36, 32), "×", false);
            self.slider(Hit(Level, x + 23, y + 46, 236, 32), e.level as f32 / 100.);
            let v = e.level as f32 / 100.;
            let value = match j {
                7..=9 => format!(
                    "{:+.1} st",
                    match j {
                        7 => -v * 12.,
                        8 => v * 12.,
                        _ => v * 24. - 12.,
                    }
                ),
                11 | 20 => format!("{:.2}×", 2f32.powf(2. * v - 1.)),
                12 => format!("{:+.1} dB", 48. * v - 24.),
                _ => format!("{}%", e.level),
            };
            self.label(x + 273, y + 44, 103, 34, &value, 16, self.txt, false);
            if j == 1 {
                for k in 0..3 {
                    let yy = y + 80 + k * 33;
                    self.label(
                        x + 10,
                        yy,
                        82,
                        28,
                        ["180 Hz", "1.2 kHz", "6 kHz"][k as usize],
                        14,
                        self.dim,
                        false,
                    );
                    let gain = e.eq[k as usize];
                    self.slider(
                        Hit(Eq(k as usize), x + 100, yy, 188, 28),
                        (gain + 15) as f32 / 30.,
                    );
                    self.label(
                        x + 300,
                        yy,
                        80,
                        28,
                        &format!("{gain} dB"),
                        14,
                        self.txt,
                        false,
                    );
                }
            }
            let y = y + extra;
            self.btn(
                Hit(Whole, x + 18, y + 85, 365, 31),
                if e.whole || e.a == e.b {
                    tr("Entire file", "کل فایل")
                } else {
                    tr("Selection only", "فقط انتخاب")
                },
                false,
            );
            self.btn(
                Hit(
                    if e.playing { Stop } else { Preview },
                    x + 18,
                    y + 128,
                    174,
                    39,
                ),
                if e.playing {
                    tr("Stop", "توقف")
                } else {
                    tr("Preview", "پیش‌شنیدن")
                },
                false,
            );
            self.btn(
                Hit(Apply, x + 205, y + 128, 178, 39),
                tr("Apply", "اعمال"),
                true,
            );
        }
    }
}
