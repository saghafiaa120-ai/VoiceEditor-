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
    fonts: HashMap<i32, HFONT>,
    bg: u32,
    panel: u32,
    cell: u32,
    txt: u32,
    dim: u32,
    line: u32,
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
            [0x0c111d, 0x151c2b, 0x20283c, 0xf0f4ff, 0xa7b3d4, 0x29354d]
        };
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        Self {
            dc,
            hover,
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
        let key = if icon { -size } else { size };
        unsafe {
            let f = *self.fonts.entry(key).or_insert_with(|| {
                CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    if size >= 18 && !icon { 600 } else { 400 },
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
                    | if left { DT_LEFT } else { DT_CENTER },
            );
            SelectObject(self.dc, old);
        }
    }
    fn btn(&mut self, b: Hit, s: &str, active: bool) {
        let Hit(a, x, y, w, h) = b;
        self.hits.push(b);
        let hot = self.hover == Some(a);
        let color = if hot {
            0x7358ea
        } else if active {
            PURPLE
        } else {
            self.cell
        };
        self.rect(x, y, w, h, 15, color);
        let glyph = s.chars().count() == 1;
        self.label(
            x,
            y,
            w,
            h,
            s,
            if glyph { 19 } else { 15 },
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
        let x = 56 + 11 * ((w - 427) / 11).clamp(39, 59);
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
        let left = if w < 1180 { 218 } else { 258 };
        let x = left + ((pos - e.start) * (w - 126 - left).max(0) as u64 / e.span) as i32;
        self.rect(x, 220, 2, height + 10, 0, 0xc653ff);
        for i in 0..9 {
            self.rect(x - 8 + i, 210 + i, 18 - i * 2, 1, 0, 0xc653ff);
        }
        Some(x)
    }
    pub fn draw(&mut self, e: &Editor, w: i32, h: i32, icon: HICON) {
        let tr = |en, fa| e.tr(en, fa);
        let l = if w < 1180 { 205 } else { 245 };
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
        self.btn(Hit(Lang, w - 128, 8, 57, 33), tr("فارسی", "EN"), false);
        self.btn(Hit(Theme, w - 62, 8, 48, 33), "", false);
        self.rect(12, 51, w - 24, 72, 24, self.panel);
        let mut x = 24;
        let bw = ((w - 427) / 11).clamp(39, 59);
        for (i, (a, s)) in [
            (Open, "\u{e8da}"),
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
                Hit(a, x, 64, bw - 4, 46),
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
            Hit(Export, w - 124, 64, 98, 46),
            tr("↑  Export", "خروجی"),
            true,
        );
        self.rect(12, 136, l - 23, 173, 22, self.panel);
        self.label(
            26,
            139,
            l - 114,
            40,
            tr("Files", "فایل‌ها"),
            18,
            self.txt,
            true,
        );
        for (x, d, s) in [(l - 85, -1, ""), (l - 51, 1, "")] {
            self.btn(Hit(Files(d), x, 145, 30, 27), s, false)
        }
        for (row, (j, t)) in e.p.iter().enumerate().skip(e.files).take(3).enumerate() {
            let y = 181 + row as i32 * 40;
            let a = Track(j);
            self.hits.push(Hit(a, 19, y, l - 38, 38));
            if j == e.idx || self.hover == Some(a) {
                self.rect(
                    19,
                    y,
                    l - 38,
                    38,
                    12,
                    if j == e.idx { 0x493995 } else { self.cell },
                )
            }
            let c = if j == e.idx { 0xffffff } else { self.txt };
            self.label(23, y, 30, 38, if t.mute { "" } else { "" }, 15, c, false);
            self.label(56, y, l - 80, 38, &t.name, 15, c, true);
        }
        self.rect(12, 319, l - 23, h - 376, 22, self.panel);
        self.label(
            26,
            323,
            l - 116,
            41,
            tr("Effects", "افکت‌ها"),
            18,
            self.txt,
            true,
        );
        for (x, d, s) in [(l - 85, -4, ""), (l - 51, 4, "")] {
            self.btn(Hit(Scroll(d), x, 330, 30, 27), s, false)
        }
        for (r, (j, (en, fa))) in fx::NAMES.iter().enumerate().skip(e.scroll).enumerate() {
            let y = 368 + 38 * r as i32;
            if y + 37 > h - 60 {
                break;
            }
            let a = Effect(j);
            self.hits.push(Hit(a, 19, y, l - 38, 36));
            if self.hover == Some(a) || e.fx == Some(j) {
                self.rect(19, y, l - 38, 36, 10, self.cell)
            }
            self.label(
                22,
                y,
                34,
                36,
                ["", "", "", "", "", "", ""][j % 7],
                16,
                self.dim,
                false,
            );
            self.label(61, y, l - 80, 36, tr(en, fa), 16, self.txt, true);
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
        self.btn(
            Hit(Listen, right - 111, 140, 110, 34),
            tr("Play mix", "پخش میکس"),
            false,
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
        }
        self.rect(l, h - 130, w - l - 12, 70, 20, self.panel);
        for (i, (a, s)) in [(In, ""), (Out, ""), (Fit, "")].into_iter().enumerate() {
            self.btn(Hit(a, l + 11 + i as i32 * 46, h - 115, 41, 40), s, false)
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
        self.btn(Hit(Spec, w - 69, h - 115, 45, 40), "", e.spec);
        self.rect(12, h - 48, w - 24, 40, 15, self.panel);
        let status = if e.busy {
            tr("Processing…", "در حال پردازش…")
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
