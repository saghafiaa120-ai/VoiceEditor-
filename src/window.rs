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
unsafe fn dialog(hwnd: HWND, a: Act) -> Option<PathBuf> {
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
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        nFilterIndex: 1,
        Flags: OFN_EXPLORER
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
    (ok != 0).then(|| {
        PathBuf::from(String::from_utf16_lossy(
            &path[..path.iter().position(|v| *v == 0).unwrap_or_default()],
        ))
    })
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
impl App {
    fn motion(&self) -> f32 {
        let t = self
            .hover_at
            .map_or(1., |v| (v.elapsed().as_secs_f32() / 0.18).min(1.));
        1. - (1. - t).powi(3)
    }
    unsafe fn action(&mut self, hwnd: HWND, mut a: Act) {
        if self.e.busy {
            return;
        }
        if self.e.playing && !matches!(a, Stop | Play | Pause) {
            return;
        }
        if let Menu(i) = a {
            let m = CreatePopupMenu();
            let items = entries(i);
            for (j, (_, en, fa)) in items.iter().enumerate() {
                AppendMenuW(m, MF_STRING, j + 1, wide(self.e.tr(en, fa)).as_ptr());
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let choice = TrackPopupMenu(m, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null());
            DestroyMenu(m);
            if choice <= 0 {
                return;
            }
            a = items[choice as usize - 1].0;
        }
        if a == Panel {
            return;
        }
        if let Some(reason) = self.e.unavailable(a) {
            self.e.status = reason.into();
            return;
        }
        if a == Help {
            MessageBoxW(hwnd,wide(self.e.tr("Drop audio or press Ctrl+O. Drag across the waveform to select. Space plays or pauses, Esc stops, R records. Use + / − to zoom around the cursor. Drag the overview to scroll. Mix uses every unmuted track. Project media stays in LocalAppData.","صدا را رها کنید یا Ctrl+O بزنید. برای انتخاب روی موج بکشید. فاصله برای پخش و مکث، Esc برای توقف و R برای ضبط است. برای جابه‌جایی، روی نمای پایین بکشید. فایل‌های پروژه در پوشه محلی برنامه می‌مانند.")).as_ptr(),wide("Voice Editor").as_ptr(),MB_OK);
            return;
        }
        let path = if matches!(a, Save | Open | AddMusic | Load | Export | Mix) {
            if matches!(a, Export | Mix) && self.e.p.is_empty() {
                return;
            }
            let Some(p) = dialog(hwnd, a) else { return };
            Some(p)
        } else {
            None
        };
        self.e.act(a, path);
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
        if w > 0 && height > 0 {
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
                let cursor = Canvas::new(dc, None, self.e.light).transport(&self.e, w, height);
                self.backdrop = Some(Backdrop {
                    bitmap: bmp,
                    w,
                    height,
                    cursor,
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
    unsafe fn event(&mut self, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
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
                let dirty = self.e.poll() || self.hover_at.is_some();
                if self.motion() >= 1. {
                    self.hover_at = None;
                }
                if active && self.e.playing && !self.closing && IsIconic(h) == 0 {
                    if let Some(bg) = self.backdrop.as_mut() {
                        let dc = GetDC(h);
                        if let Some(x) = bg.cursor {
                            let mem = CreateCompatibleDC(dc);
                            let old = SelectObject(mem, bg.bitmap);
                            BitBlt(
                                dc,
                                x - 9,
                                209,
                                21,
                                bg.height - 383,
                                mem,
                                x - 9,
                                209,
                                SRCCOPY,
                            );
                            SelectObject(mem, old);
                            DeleteDC(mem);
                        }
                        bg.cursor =
                            Canvas::new(dc, None, self.e.light).transport(&self.e, bg.w, bg.height);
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
                        if matches!(b.0, Wave | Overview | Volume | Level | Gain | Eq(_)) {
                            self.drag = Some(b);
                            self.anchor = None;
                            SetCapture(h);
                        } else {
                            self.action(h, b.0)
                        }
                    }
                }
                if let Some(b) = self.drag {
                    self.e
                        .drag(b.0, (x - b.1) as f32 / b.3.max(1) as f32, &mut self.anchor)
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if self.drag.is_some_and(|b| b.0 == Gain) {
                    self.e.changed(false)
                }
                self.drag = None;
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
                self.action(
                    h,
                    if p.x < sidebar && p.y >= 356 {
                        Scroll(d)
                    } else if p.x < sidebar {
                        Files(d)
                    } else if d < 0 {
                        In
                    } else {
                        Out
                    },
                );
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
                self.action(h, a)
            }
            _ => return None,
        }
        let mut bounds = RECT::default();
        GetClientRect(h, &mut bounds);
        self.e.scroll = self
            .e
            .scroll
            .min(fx::NAMES.len().saturating_sub(effect_rows(bounds.bottom)));
        InvalidateRect(h, null(), 0);
        Some(0)
    }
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
    if let Some(r) = APP.with(|a| {
        a.try_borrow_mut()
            .ok()
            .and_then(|mut app| app.event(h, msg, w, l))
    }) {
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
