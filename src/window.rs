use crate::{
    audio::*,
    editor::{
        Act::{self, *},
        Editor,
    },
    fx,
    ui::*,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::Ordering::Relaxed,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
struct Backdrop {
    bitmap: HBITMAP,
    w: i32,
    height: i32,
    cursor: Option<i32>,
    lane_cursor: Option<i32>,
}
impl Drop for Backdrop {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}
#[derive(Default)]
struct App {
    backdrop: Option<Backdrop>,
    e: Editor,
    hits: Vec<Hit>,
    hover: Option<Act>,
    drag: Option<Hit>,
    anchor: Option<u64>,
    closing: bool,
    hover_at: Option<std::time::Instant>,
}
thread_local! {static APP:RefCell<App>=RefCell::default();}
fn dialog_title(a: Act, fa: bool) -> &'static str {
    let (en, fa_text) = match a {
        Open => ("Open audio", "باز کردن صدا"),
        Load => ("Open project", "باز کردن پروژه"),
        Save => ("Save project", "ذخیره پروژه"),
        Export => ("Export track", "خروجی ترک"),
        Mix => ("Export mix", "خروجی میکس"),
        AddMusic => ("Add background music", "افزودن موسیقی پس‌زمینه"),
        _ => unreachable!(),
    };
    if fa {
        fa_text
    } else {
        en
    }
}
fn valid_extension(a: Act, path: &std::path::Path) -> bool {
    let ext = path.extension().unwrap_or_default();
    match a {
        Save | Load => ext.eq_ignore_ascii_case("ve"),
        Export | Mix => ["wav", "mp3", "ogg", "aac", "flac", "m4a"]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s)),
        _ => true,
    }
}
unsafe fn dialog(hwnd: HWND, a: Act, fa: bool) -> std::io::Result<Option<Vec<PathBuf>>> {
    let title = wide(dialog_title(a, fa));
    let save = matches!(a, Save | Export | Mix);
    let filter=wide(match a{
Save|Load=>"Voice Editor project\0*.ve\0",
Open|AddMusic=>"Audio\0*.wav;*.mp3;*.ogg;*.flac;*.aac;*.m4a;*.opus;*.wma\0All files\0*.*\0",
_=>"WAV float\0*.wav\0MP3\0*.mp3\0FLAC\0*.flac\0OGG Vorbis\0*.ogg\0AAC\0*.aac\0M4A\0*.m4a\0"});
    let mut path = vec![0u16; 32768];
    let ext = wide(if matches!(a, Save | Load) {
        "ve"
    } else {
        "wav"
    });
    let mut of = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        nFilterIndex: 1,
        Flags: OFN_EXPLORER
            | if matches!(a, Open | AddMusic) {
                OFN_ALLOWMULTISELECT
            } else {
                0
            }
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = if save {
        GetSaveFileNameW(&mut of)
    } else {
        GetOpenFileNameW(&mut of)
    };
    if ok == 0 {
        let code = CommDlgExtendedError();
        return if code == 0 {
            Ok(None)
        } else {
            Err(std::io::Error::other(format!(
                "Windows dialog error {code:#x}"
            )))
        };
    }
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let mut parts = path
        .split(|&v| v == 0)
        .take_while(|part| !part.is_empty())
        .map(|part| PathBuf::from(OsString::from_wide(part)));
    let Some(first) = parts.next() else {
        return Ok(None);
    };
    let mut paths: Vec<_> = parts.map(|name| first.join(name)).collect();
    if paths.is_empty() {
        paths.push(first);
    }
    if paths.iter().any(|path| !valid_extension(a, path)) {
        return Err(std::io::Error::other(match (fa, a) {
            (true, Load | Save) => "پسوند پروژه باید ‎.ve باشد",
            (false, Load | Save) => "Use .ve for a project",
            (true, _) => "پسوند صوتی معتبر انتخاب کنید",
            _ => "Use WAV, MP3, FLAC, OGG, AAC or M4A",
        }));
    }
    Ok(Some(paths))
}
fn entries(i: usize) -> Vec<(Act, &'static str, &'static str)> {
    match i {
        0 => vec![
            (Open, "Open audio    Ctrl+O", "باز کردن صدا"),
            (Load, "Open project", "باز کردن پروژه"),
            (Save, "Save project    Ctrl+S", "ذخیره پروژه"),
            (Export, "Export track    Ctrl+E", "خروجی ترک"),
            (Close, "Close track    Ctrl+W", "بستن ترک"),
            (Clear, "New project", "پروژه جدید"),
        ],
        1 => vec![
            (Undo, "Undo    Ctrl+Z", "واگرد"),
            (Redo, "Redo    Ctrl+Y", "بازانجام"),
            (Cut, "Cut    Ctrl+X", "برش"),
            (Copy, "Copy    Ctrl+C", "کپی"),
            (Paste, "Paste    Ctrl+V", "چسباندن"),
            (Delete, "Delete    Del", "حذف"),
            (All, "Select all    Ctrl+A", "انتخاب همه"),
            (Join, "Append next track", "افزودن ترک بعدی به انتها"),
        ],
        2 => vec![
            (In, "Zoom in    +", "بزرگ‌نمایی"),
            (Out, "Zoom out    -", "کوچک‌نمایی"),
            (Fit, "Fit    0", "نمایش کامل"),
            (Spec, "Toggle spectrogram    S", "نمایش طیف"),
            (Theme, "Switch theme", "تغییر پوسته"),
            (Lang, "فارسی / English", "English / فارسی"),
        ],
        3 => fx::NAMES
            .iter()
            .enumerate()
            .map(|(i, (en, fa))| (Effect(i), *en, *fa))
            .collect(),
        4 => vec![
            (
                AddMusic,
                "Add background music    Ctrl+B",
                "افزودن موسیقی پس‌زمینه",
            ),
            (
                Background,
                "Toggle background role",
                "تغییر نقش ترک به پس‌زمینه یا اصلی",
            ),
            (
                Duck,
                "Toggle automatic ducking",
                "کاهش خودکار موسیقی هنگام صحبت",
            ),
            (Listen, "Play mix    M", "پخش میکس"),
            (Mix, "Export mix", "خروجی میکس"),
            (Mute, "Toggle mute", "قطع یا وصل ترک"),
            (Offset(-1), "Earlier 100 ms", "صد میلی‌ثانیه زودتر"),
            (Offset(1), "Later 100 ms", "صد میلی‌ثانیه دیرتر"),
        ],
        _ => vec![(Help, "Voice Editor · Shortcuts", "راهنمای میان‌برها")],
    }
}
fn menu_flags(e: &Editor, a: Act) -> u32 {
    let track = e.p.get(e.idx);
    let checked = match a {
        Mute => track.is_some_and(|t| t.mute),
        Background => track.is_some_and(|t| t.background),
        Duck => track.is_some_and(|t| t.background && t.duck),
        Spec => e.spec,
        Theme => e.light,
        Effect(j) => e.fx == Some(j),
        _ => false,
    };
    let enabled = if e.unavailable(a).is_some() {
        MF_GRAYED
    } else {
        MF_ENABLED
    };
    enabled | if checked { MF_CHECKED } else { MF_UNCHECKED }
}
type MenuItem = (Act, &'static str, &'static str);
unsafe fn make_menu(e: &Editor, items: &[MenuItem]) -> HMENU {
    let m = CreatePopupMenu();
    if m.is_null() {
        return m;
    }
    for (j, &(a, en, fa)) in items.iter().enumerate() {
        let label = if e.fa {
            if let Some((_, key)) = en.split_once("    ") {
                format!("{fa}\t{key}")
            } else {
                fa.to_owned()
            }
        } else {
            en.replace("    ", "\t")
        };
        if AppendMenuW(
            m,
            MF_STRING | menu_flags(e, a),
            j + 1,
            wide(&label).as_ptr(),
        ) == 0
        {
            DestroyMenu(m);
            return null_mut();
        }
    }
    m
}
impl App {
    fn motion(&self) -> f32 {
        let t = self
            .hover_at
            .map_or(1., |v| (v.elapsed().as_secs_f32() / 0.18).min(1.));
        1. - (1. - t).powi(3)
    }
    unsafe fn paint(&mut self, h: HWND, print: HDC) {
        let mut ps = PAINTSTRUCT::default();
        let dc = if print.is_null() {
            BeginPaint(h, &mut ps)
        } else {
            print
        };
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let (w, height) = (r.right, r.bottom);
        if w >= 500 && height > 0 {
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, height);
            let old = SelectObject(mem, bmp);
            let mut c = Canvas::new(mem, self.hover, self.e.light);
            c.motion = self.motion();
            c.draw(
                &self.e,
                w,
                height,
                LoadIconW(GetModuleHandleW(null()), 1usize as _),
            );
            self.hits = std::mem::take(&mut c.hits);
            BitBlt(dc, 0, 0, w, height, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            if self.e.playing && !bmp.is_null() && print.is_null() {
                let mut overlay = Canvas::new(dc, None, self.e.light);
                let cursor = overlay.transport(&self.e, w, height);
                let lane_cursor = overlay.timeline_cursor(&self.e, w, height);
                self.backdrop = Some(Backdrop {
                    bitmap: bmp,
                    w,
                    height,
                    cursor,
                    lane_cursor,
                });
            } else {
                self.backdrop = None;
                DeleteObject(bmp);
            }
            DeleteDC(mem);
        }
        if print.is_null() {
            EndPaint(h, &ps);
        }
    }
    fn drag_to(&mut self, hit: Hit, x: i32) {
        if matches!(hit.0, MoveTrack(_)) {
            self.e.move_track_to(x);
        } else {
            self.e.drag(
                hit.0,
                (x - hit.1) as f32 / hit.3.max(1) as f32,
                &mut self.anchor,
            );
        }
    }
    fn finish_drag(&mut self) {
        if let Some(hit) = self.drag.take() {
            if matches!(hit.0, MoveTrack(_)) {
                self.e.finish_track_move();
            }
            if matches!(hit.0, Gain | TrackGain(_)) && self.anchor.is_some() {
                self.e.changed(false);
            }
        }
        self.anchor = None;
    }
    unsafe fn event(
        &mut self,
        h: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        command: &mut Option<Act>,
    ) -> Option<LRESULT> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        if self.drag.is_some()
            && matches!(
                msg,
                WM_KEYDOWN
                    | WM_CLOSE
                    | WM_DROPFILES
                    | WM_LBUTTONDOWN
                    | WM_MOUSEWHEEL
                    | WM_CANCELMODE
            )
        {
            self.finish_drag();
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
        match msg {
            WM_PRINTCLIENT => {
                self.paint(h, w as HDC);
                return Some(0);
            }
            WM_PAINT => {
                self.paint(h, null_mut());
                return Some(0);
            }
            WM_TIMER => {
                let active = self.e.playing && !self.e.analyzing;
                let cached = self.e.lane_peaks.len();
                let dirty = self.e.poll() || self.hover_at.is_some();
                if self.motion() >= 1. {
                    self.hover_at = None;
                }
                if active
                    && cached == self.e.lane_peaks.len()
                    && self.e.playing
                    && !self.closing
                    && IsIconic(h) == 0
                {
                    if let Some(bg) = self.backdrop.as_mut() {
                        let dc = GetDC(h);
                        let bottom = wave_bottom(bg.height, self.e.p.len());
                        let mem = CreateCompatibleDC(dc);
                        let old = SelectObject(mem, bg.bitmap);
                        if let Some(x) = bg.cursor {
                            BitBlt(dc, x - 9, 209, 21, bottom - 207, mem, x - 9, 209, SRCCOPY);
                        }
                        if let Some(x) = bg.lane_cursor {
                            let y = bottom + 29;
                            BitBlt(dc, x, y, 2, bg.height - 180 - y, mem, x, y, SRCCOPY);
                        }
                        SelectObject(mem, old);
                        DeleteDC(mem);
                        let mut overlay = Canvas::new(dc, None, self.e.light);
                        bg.cursor = overlay.transport(&self.e, bg.w, bg.height);
                        bg.lane_cursor = overlay.timeline_cursor(&self.e, bg.w, bg.height);
                        ReleaseDC(h, dc);
                        return Some(0);
                    }
                }
                if self.closing && self.e.playing {
                    self.e.state.stop.store(true, Relaxed);
                }
                if self.closing && !self.e.playing && !self.e.busy {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                    self.closing = false;
                }
                if !dirty {
                    return Some(0);
                }
            }
            WM_CLOSE => {
                if !self.e.playing && !self.e.busy {
                    return None;
                }
                self.closing = true;
                self.e.state.stop.store(true, Relaxed);
            }
            WM_DROPFILES => {
                let drop = w as HDROP;
                let mut paths = vec![];
                for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
                    let mut path = vec![0; 32768];
                    let n = DragQueryFileW(drop, i, path.as_mut_ptr(), 32768);
                    paths.push(PathBuf::from(String::from_utf16_lossy(&path[..n as usize])));
                }
                DragFinish(drop);
                self.e.open(paths);
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN => {
                let hit = self.hits.iter().rev().find(|h| h.contains(x, y)).copied();
                let hover = hit.map(|b| b.0);
                if msg == WM_MOUSEMOVE && self.hover == hover && self.drag.is_none() {
                    return Some(0);
                }
                if self.hover != hover {
                    self.hover_at = if matches!(hover, None | Some(Wave | Overview | Panel)) {
                        None
                    } else {
                        Some(std::time::Instant::now())
                    };
                }
                self.hover = hover;
                if msg == WM_LBUTTONDOWN {
                    if let Some(b) = hit {
                        if matches!(
                            b.0,
                            Wave | Overview
                                | Volume
                                | Level
                                | Gain
                                | TrackGain(_)
                                | MoveTrack(_)
                                | Eq(_)
                        ) {
                            if b.0 != Volume && (self.e.busy || self.e.recording) {
                                return Some(0);
                            }
                            if let MoveTrack(i) = b.0 {
                                let mut rect = RECT::default();
                                GetClientRect(h, &mut rect);
                                self.e.begin_track_move(
                                    i,
                                    x,
                                    timeline_width(rect.right),
                                    GetKeyState(VK_SHIFT as i32) < 0,
                                );
                            }
                            self.drag = Some(b);
                            self.anchor = None;
                            SetCapture(h);
                        } else {
                            *command = Some(b.0)
                        }
                    }
                }
                if let Some(b) = self.drag {
                    self.drag_to(b, x);
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if msg == WM_LBUTTONUP {
                    if let Some(b) = self.drag {
                        self.drag_to(b, x);
                    }
                }
                self.finish_drag();
                if msg == WM_LBUTTONUP {
                    ReleaseCapture();
                }
            }
            WM_MOUSEWHEEL => {
                let mut bounds = RECT::default();
                GetClientRect(h, &mut bounds);
                let sidebar = sidebar_width(bounds.right);
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                let d = if (w >> 16) as i16 > 0 { -1 } else { 1 };
                *command = Some(if p.x < sidebar && p.y >= 356 {
                    Scroll(d)
                } else if p.x < sidebar {
                    Files(d)
                } else if !self.e.p.is_empty()
                    && p.y > wave_bottom(bounds.bottom, self.e.p.len())
                    && p.y < bounds.bottom - 176
                {
                    TimelineScroll(d)
                } else if d < 0 {
                    In
                } else {
                    Out
                });
            }
            WM_KEYDOWN => {
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                let a = if ctrl {
                    match w {
                        79 => Open,
                        66 => AddMusic,
                        83 => Save,
                        69 => Export,
                        87 => Close,
                        90 => Undo,
                        89 => Redo,
                        88 => Cut,
                        67 => Copy,
                        86 => Paste,
                        65 => All,
                        _ => return None,
                    }
                } else {
                    match w {
                        13 if self.e.fx.is_some() && self.e.playing => Stop,
                        13 if self.e.fx.is_some() => Preview,
                        32 if self.e.recording => Stop,
                        32 if self.e.playing => Pause,
                        32 => Play,
                        27 if self.e.playing => Stop,
                        27 => Cancel,
                        46 => Delete,
                        82 => Record,
                        83 => Spec,
                        77 => Listen,
                        187 | 107 => In,
                        189 | 109 => Out,
                        48 => Fit,
                        _ => return None,
                    }
                };
                *command = Some(a)
            }
            _ => return None,
        }
        let mut bounds = RECT::default();
        GetClientRect(h, &mut bounds);
        self.e.timeline_first = self.e.timeline_first.min(
            self.e
                .p
                .len()
                .saturating_sub(timeline_rows(bounds.bottom, self.e.p.len())),
        );
        self.e.scroll = self
            .e
            .scroll
            .min(fx::NAMES.len().saturating_sub(effect_rows(bounds.bottom)));
        InvalidateRect(h, null(), 0);
        Some(0)
    }
}
unsafe fn action(hwnd: HWND, mut a: Act) {
    if let Menu(i) = a {
        let items = entries(i);
        let m = APP.with(|app| make_menu(&app.borrow().e, &items));
        if m.is_null() {
            APP.with(|app| app.borrow_mut().e.status = std::io::Error::last_os_error().to_string());
            return;
        }
        let mut pt = POINT {
            x: 211 + 76 * i as i32,
            y: 48,
        };
        ClientToScreen(hwnd, &mut pt);
        let choice = TrackPopupMenu(m, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(m);
        if choice <= 0 {
            return;
        }
        let Some(item) = items.get(choice as usize - 1) else {
            return;
        };
        a = item.0;
    }
    if a == Panel {
        return;
    }
    if let Some(reason) = APP.with(|app| app.borrow().e.unavailable(a)) {
        APP.with(|app| app.borrow_mut().e.status = reason.into());
        return;
    }
    let fa = APP.with(|app| app.borrow().e.fa);
    if a == Help {
        MessageBoxW(hwnd,wide(if !fa { "Drop audio or press Ctrl+O. Drag across the waveform to select. Space plays or pauses, Esc stops, R records. Use + / − to zoom around the cursor. Drag the overview to scroll. Mix uses every unmuted track. Project media stays in LocalAppData." } else { "صدا را رها کنید یا Ctrl+O بزنید. برای انتخاب روی موج بکشید. فاصله برای پخش و مکث، Esc برای توقف و R برای ضبط است. برای جابه‌جایی، روی نمای پایین بکشید. فایل‌های پروژه در پوشه محلی برنامه می‌مانند." }).as_ptr(),wide("Voice Editor").as_ptr(),MB_OK);
        return;
    }
    let path = if matches!(a, Save | Open | AddMusic | Load | Export | Mix) {
        match dialog(hwnd, a, fa) {
            Ok(Some(paths)) if matches!(a, Open | AddMusic) => {
                APP.with(|app| app.borrow_mut().e.import_files(paths, a == AddMusic));
                return;
            }
            Ok(Some(paths)) => paths.into_iter().next(),
            Ok(None) => return,
            Err(err) => {
                APP.with(|app| app.borrow_mut().e.status = err.to_string());
                return;
            }
        }
    } else {
        None
    };
    APP.with(|app| app.borrow_mut().e.act(a, path));
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        WM_GETMINMAXINFO => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 1020, y: 690 };
            return 0;
        }
        // SendMessage and rapid clicks can precede WM_PAINT after opening a panel.
        // Refresh the hit list before dispatching against the new layout.
        WM_LBUTTONDOWN => {
            UpdateWindow(h);
        }
        WM_ERASEBKGND => return 1,
        _ => (),
    }
    let mut command = None;
    if let Some(r) = APP.with(|a| {
        a.try_borrow_mut()
            .ok()
            .and_then(|mut app| app.event(h, msg, w, l, &mut command))
    }) {
        if let Some(a) = command {
            action(h, a);
            InvalidateRect(h, null(), 0);
        }
        return r;
    }
    DefWindowProcW(h, msg, w, l)
}
pub fn run_app() {
    unsafe {
        SetProcessDPIAware();
        let root = dir();
        if std::fs::create_dir_all(&root).is_err() {
            return;
        }
        APP.with(|a| {
            let mut app = a.borrow_mut();
            if let Ok(s) = std::fs::read(root.join("settings")) {
                app.e.light = s.first() == Some(&1);
                app.e.fa = s.get(1) == Some(&1);
            }
            let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
            if !args.is_empty() {
                app.e.open(args)
            } else if root.join("autosave.ve").exists() {
                app.e.open(vec![root.join("autosave.ve")])
            }
        });
        let name = wide("Voice Editor");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1usize as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            name.as_ptr(),
            name.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1380.min(GetSystemMetrics(SM_CXSCREEN)),
            850.min(GetSystemMetrics(SM_CYSCREEN) - 50),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        SetTimer(h, 1, 45, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod menu_tests;
