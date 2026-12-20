use crate::{analysis::*, audio::*, device::*, fx};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Listen,
    AddMusic,
    Background,
    Duck,
    Panel,
    Open,
    Save,
    Load,
    Clear,
    Export,
    Mix,
    Play,
    Pause,
    Stop,
    Record,
    Cut,
    Copy,
    Paste,
    Delete,
    Undo,
    Redo,
    All,
    Close,
    Join,
    In,
    Out,
    Fit,
    Spec,
    Theme,
    Lang,
    Help,
    Wave,
    Overview,
    Volume,
    Level,
    LevelStep(i8),
    Gain,
    TrackGain(usize),
    MoveTrack(usize),
    TimelineScroll(i32),
    Offset(i32),
    Mute,
    Track(usize),
    Effect(usize),
    Preview,
    Apply,
    Cancel,
    Menu(usize),
    Eq(usize),
    Scroll(i32),
    Files(i32),
    Whole,
}
use Act::*;
enum Event {
    Added(Project),
    Loaded(Project),
    EffectDone(crate::audio::Track, bool),
    Saved,
    Ended(Option<crate::audio::Track>),
}
type Output = R<Event>;
#[derive(Clone)]
struct EditState {
    tracks: Project,
    index: usize,
    selection: (u64, u64),
    cursor: u64,
}
struct TrackMove {
    index: usize,
    origin_x: i32,
    offset: u64,
    span: u64,
    frames_per_pixel: f64,
    changed: bool,
}
pub struct Editor {
    pub p: Project,
    pub idx: usize,
    pub a: u64,
    pub b: u64,
    pub cursor: u64,
    pub start: u64,
    pub span: u64,
    pub spec: bool,
    pub light: bool,
    pub fa: bool,
    pub view: View,
    pub lane_peaks: HashMap<Vec<Clip>, Vec<[f32; 2]>>,
    lanes_rx: Receiver<(Vec<Clip>, Vec<[f32; 2]>)>,
    pub analyzing: bool,
    pub fx: Option<usize>,
    pub level: u32,
    pub eq: [i32; 3],
    pub whole: bool,
    pub scroll: usize,
    pub files: usize,
    pub timeline_first: usize,
    track_move: Option<TrackMove>,
    pub playing: bool,
    pub meters: [f32; 2],
    pub recording: bool,
    pub busy: bool,
    pub processing: Act,
    levels: [u32; fx::NAMES.len()],
    pub state: Arc<Transport>,
    pub status: String,
    pub base: u64,
    pub mix: bool,
    undo: Vec<EditState>,
    redo: Vec<EditState>,
    clip: Vec<Clip>,
    recv: Receiver<Output>,
    analysis: Receiver<R<View>>,
    preview: Option<Temp>,
}
fn worker_result<T>(rx: &Receiver<R<T>>) -> Option<R<T>> {
    match rx.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(std::io::Error::other(
            "Audio worker exited unexpectedly",
        ))),
    }
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            p: vec![],
            idx: 0,
            a: 0,
            b: 0,
            cursor: 0,
            start: 0,
            span: 0,
            spec: false,
            light: false,
            fa: false,
            view: View::default(),
            lane_peaks: HashMap::new(),
            lanes_rx: mpsc::channel().1,
            analyzing: false,
            fx: None,
            level: 60,
            eq: [6, -2, 3],
            whole: false,
            scroll: 0,
            files: 0,
            timeline_first: 0,
            track_move: None,
            playing: false,
            meters: [0.; 2],
            recording: false,
            busy: false,
            processing: Open,
            levels: std::array::from_fn(|i| if matches!(i, 3 | 16) { 100 } else { 65 }),
            state: Arc::default(),
            status: String::new(),
            base: 0,
            mix: false,
            undo: vec![],
            redo: vec![],
            clip: vec![],
            recv: mpsc::channel().1,
            analysis: mpsc::channel().1,
            preview: None,
        }
    }
}
impl Editor {
    pub fn tr<'a>(&self, en: &'a str, fa: &'a str) -> &'a str {
        if self.fa {
            fa
        } else {
            en
        }
    }
    pub fn len(&self) -> u64 {
        self.p.get(self.idx).map_or(0, crate::audio::Track::len)
    }
    pub fn range(&self) -> (u64, u64) {
        if self.a == self.b || self.whole && self.fx.is_some() {
            (0, self.len())
        } else {
            (self.a, self.b)
        }
    }
    pub fn pos(&self) -> u64 {
        if self.playing {
            self.base + self.state.frame.load(Relaxed)
        } else {
            self.cursor
        }
    }
    pub fn refresh(&mut self, reset: bool) {
        let id = GENERATION.fetch_add(1, Relaxed) + 1;
        if reset {
            self.view = View::default();
            self.start = 0;
            self.span = self.len();
            self.a = 0;
            self.b = 0;
            self.cursor = 0;
            self.files = self.idx.saturating_sub(2);
            self.timeline_first = self.idx.saturating_sub(1);
            self.fx = None;
        }
        self.analyzing = self.len() > 0;
        if reset {
            self.lane_peaks
                .retain(|clips, _| self.p.iter().any(|t| t.clips == *clips));
        }
        let missing: Vec<_> = self
            .p
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                *i != self.idx && t.len() > 0 && !self.lane_peaks.contains_key(&t.clips)
            })
            .map(|(_, t)| t.clone())
            .collect();
        let (lanes_tx, lanes_rx) = mpsc::channel();
        self.lanes_rx = lanes_rx;
        if self.analyzing || !missing.is_empty() {
            let (tx, rx) = mpsc::channel();
            self.analysis = rx;
            let (t, start, span, spec, overview) = (
                self.p[self.idx].clone(),
                self.start,
                self.span,
                self.spec,
                self.lane_peaks
                    .get(&self.p[self.idx].clips)
                    .unwrap_or(&self.view.overview)
                    .clone(),
            );
            thread::spawn(move || {
                if span > 0 {
                    let _ = tx.send(analyze(t, start, span, spec, id, overview));
                }
                let mut buf = vec![0.; 32768];
                for track in missing {
                    if GENERATION.load(Relaxed) != id {
                        break;
                    }
                    if let Ok(peaks) = track_overview(&track, id, &mut buf) {
                        if peaks.is_empty() || lanes_tx.send((track.clips, peaks)).is_err() {
                            break;
                        }
                    }
                }
            });
        }
    }
    fn snapshot(&self) -> EditState {
        EditState {
            tracks: self.p.clone(),
            index: self.idx,
            selection: (self.a, self.b),
            cursor: self.cursor,
        }
    }
    fn remember(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn changed(&mut self, reset: bool) {
        self.idx = self.idx.min(self.p.len().saturating_sub(1));
        if reset {
            self.refresh(true)
        }
        if let Err(e) = save(&self.p, &dir().join("autosave.ve")) {
            self.status = e.to_string()
        }
    }
    fn job(&mut self, action: Act, f: impl FnOnce() -> Output + Send + 'static) {
        self.busy = true;
        self.processing = action;
        let (tx, rx) = mpsc::channel();
        self.recv = rx;
        thread::spawn(move || {
            let _ = tx.send(f());
        });
    }
    pub fn open(&mut self, paths: Vec<PathBuf>) {
        self.import_files(paths, false);
    }
    pub fn import_files(&mut self, paths: Vec<PathBuf>, background: bool) {
        if self.busy || self.recording || paths.is_empty() {
            return;
        }
        self.interrupt_playback();
        self.job(if background { AddMusic } else { Open }, move || {
            if !background
                && paths.len() == 1
                && paths[0]
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("ve"))
            {
                load(&paths[0]).map(Event::Loaded)
            } else {
                let mut tracks: Project = Vec::with_capacity(paths.len());
                for path in paths {
                    let mut track = match import(&path) {
                        Ok(track) => track,
                        Err(err) => {
                            for track in tracks {
                                drop(Temp(track.clips[0].path.clone()));
                            }
                            return Err(err);
                        }
                    };
                    if background {
                        track.background = true;
                        track.duck = true;
                        track.gain = 0.25;
                    }
                    tracks.push(track);
                }
                Ok(Event::Added(tracks))
            }
        })
    }
    pub fn poll(&mut self) -> bool {
        let mut dirty = self.playing || self.meters.iter().any(|v| *v > 0.001);
        for (meter, peak) in self.meters.iter_mut().zip(&self.state.peak) {
            let p = if self.playing && !self.state.pause.load(Relaxed) {
                peak.load(Relaxed) as f32 / 32768.
            } else {
                0.
            };
            *meter = p.max(*meter * 0.8);
        }
        if self.analyzing {
            if let Some(r) = worker_result(&self.analysis) {
                self.analyzing = false;
                dirty = true;
                match r {
                    Ok(v) => {
                        self.lane_peaks
                            .entry(self.p[self.idx].clips.clone())
                            .or_insert_with(|| v.overview.clone());
                        self.view = v;
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        }
        for (clips, peaks) in self.lanes_rx.try_iter() {
            self.lane_peaks.insert(clips, peaks);
            dirty = true;
        }
        if let Some(result) = (self.busy || self.playing)
            .then(|| worker_result(&self.recv))
            .flatten()
        {
            dirty = true;
            self.busy = false;
            self.playing = false;
            self.recording = false;
            match result {
                Err(e) => self.status = e.to_string(),
                Ok(Event::Saved) => self.status = self.tr("Saved", "ذخیره شد").into(),
                Ok(Event::Ended(None)) => {
                    if !self.mix {
                        self.cursor = (self.base + self.state.frame.load(Relaxed)).min(self.len());
                        if self.cursor == self.len() {
                            self.cursor = 0
                        }
                    }
                }
                Ok(Event::Ended(Some(t))) => self.add(vec![t]),
                Ok(Event::Added(p)) => self.add(p),
                Ok(Event::Loaded(p)) => {
                    self.remember();
                    self.p = p;
                    self.idx = 0;
                    self.changed(true)
                }
                Ok(Event::EffectDone(t, true)) => {
                    self.preview = Some(Temp(t.clips[0].path.clone()));
                    self.play(vec![t], false, self.range().0, false)
                }
                Ok(Event::EffectDone(t, false)) => {
                    let (a, b) = self.range();
                    self.replace(a, b, &t.clips)
                }
            }
        }
        dirty
    }
    fn add(&mut self, p: Project) {
        self.remember();
        self.p.extend(p);
        self.idx = self.p.len() - 1;
        self.changed(true)
    }
    fn replace(&mut self, a: u64, b: u64, c: &[Clip]) {
        self.remember();
        self.p[self.idx].splice(a, b, c);
        self.changed(true);
        self.a = a;
        self.b = a + c.iter().map(|s| s.len).sum::<u64>();
        self.cursor = a;
    }
    fn play(&mut self, p: Project, input: bool, base: u64, mix: bool) {
        self.base = base;
        self.mix = mix;
        let s = Arc::new(Transport {
            gains: p.iter().map(|t| t.gain.to_bits().into()).collect(),
            ..Transport::default()
        });
        s.volume.store(self.state.volume.load(Relaxed), Relaxed);
        self.state = s.clone();
        self.playing = true;
        self.recording = input;
        let (tx, rx) = mpsc::channel();
        self.recv = rx;
        let preview = self.preview.take();
        thread::spawn(move || {
            let _preview = preview;
            let _ = tx.send(stream(input, p, if mix { base } else { 0 }, &s).map(Event::Ended));
        });
    }
    fn interrupt_playback(&mut self) {
        if self.playing && !self.recording {
            if !self.mix {
                self.cursor = self.pos().min(self.len());
            }
            self.state.stop.store(true, Relaxed);
            self.playing = false;
        }
    }
    pub fn unavailable(&self, act: Act) -> Option<&'static str> {
        if self.busy {
            return Some(self.tr("Processing…", "در حال پردازش…"));
        }
        if self.recording && !matches!(act, Volume | Stop | Menu(_) | Help) {
            return Some(self.tr("Stop recording first", "ابتدا ضبط را متوقف کنید"));
        }
        let selected = self.a < self.b;
        match act {
            Pause if !self.playing || self.recording => {
                Some(self.tr("Play audio to pause it", "ابتدا پخش را شروع کنید"))
            }
            Stop if !self.playing => Some(self.tr("Nothing playing", "پخش متوقف است")),
            Undo if self.undo.is_empty() => {
                Some(self.tr("No changes to undo", "تغییری برای واگرد نیست"))
            }
            Redo if self.redo.is_empty() => {
                Some(self.tr("Nothing to redo", "موردی برای بازانجام نیست"))
            }
            Cut | Copy | Delete if !selected => Some(self.tr(
                "Drag on the wave to select audio",
                "بخشی از موج را انتخاب کنید",
            )),
            Paste if self.clip.is_empty() => {
                Some(self.tr("Copy or cut audio first", "ابتدا بخشی را کپی یا برش دهید"))
            }
            Offset(d)
                if self.p.get(self.idx).is_some_and(|t| {
                    (d < 0 && t.offset == 0) || (d > 0 && t.offset >= RATE * 86400)
                }) =>
            {
                Some(self.tr("Track delay limit reached", "به حد تأخیر ترک رسیدید"))
            }
            Join if self.p.len() < 2 => {
                Some(self.tr("Add another track first", "یک ترک دیگر اضافه کنید"))
            }
            Duck if !self.p.get(self.idx).is_some_and(|t| t.background) => {
                Some(self.tr("Choose a background track", "ترک پس‌زمینه را انتخاب کنید"))
            }
            Open | AddMusic | Record | Lang | Theme | Help | Menu(_) | Load | Scroll(_)
            | Volume | Undo | Redo => None,
            _ if self.p.is_empty() => {
                Some(self.tr("Open or record audio first", "ابتدا صدا باز یا ضبط کنید"))
            }
            Play if self.p.len() > 1 && !selected => self.unavailable(Listen),
            Play | Export | Effect(_) | Apply | Preview | All | In | Out | Fit | Spec
                if self.len() == 0 =>
            {
                Some(self.tr("Empty track", "ترک خالی است"))
            }
            Listen | Mix if self.p.iter().all(|t| t.mute || t.len() == 0) => {
                Some(self.tr("Unmute a track first", "صدای یک ترک را فعال کنید"))
            }
            _ => None,
        }
    }
    pub fn act(&mut self, act: Act, path: Option<PathBuf>) {
        self.status.clear();
        if self.busy {
            return;
        }
        if self.playing && !self.recording && !matches!(act, Stop | Play | Pause) {
            self.interrupt_playback();
        }
        if self.playing {
            match act {
                Stop => self.state.stop.store(true, Relaxed),
                Pause if !self.recording => {
                    self.state.pause.fetch_xor(true, Relaxed);
                }
                Play if !self.recording => self.state.pause.store(false, Relaxed),
                _ => (),
            }
            return;
        }
        let i = self.idx;
        let (a, b) = (self.a, self.b);
        match act {
            AddMusic => {
                if let Some(path) = path {
                    self.import_files(vec![path], true);
                }
            }
            Background | Duck if !self.p.is_empty() => {
                self.remember();
                let t = &mut self.p[i];
                if act == Background {
                    t.background = !t.background;
                    t.duck = t.background;
                    t.gain = if t.background { 0.25 } else { 1. };
                } else if t.background {
                    t.duck = !t.duck
                }
                self.changed(false)
            }
            Open | Load => {
                if let Some(p) = path {
                    self.open(vec![p])
                }
            }
            Save | Export | Mix => {
                if let Some(path) = path {
                    let p = if act == Export {
                        if self.p.is_empty() {
                            return;
                        }
                        vec![self.p[i].region(0, self.len())]
                    } else {
                        self.p.clone()
                    };
                    self.job(act, move || {
                        if act == Save {
                            save(&p, &path)?
                        } else {
                            export(p, &path)?
                        }
                        Ok(Event::Saved)
                    })
                }
            }
            Record => self.play(vec![], true, 0, false),
            Undo | Redo => {
                let previous = if act == Undo {
                    self.undo.pop()
                } else {
                    self.redo.pop()
                };
                if let Some(state) = previous {
                    let current = self.snapshot();
                    if act == Undo {
                        self.redo.push(current);
                    } else {
                        self.undo.push(current);
                    }
                    self.p = state.tracks;
                    self.idx = state.index;
                    self.changed(true);
                    (self.a, self.b) = state.selection;
                    self.cursor = state.cursor;
                }
            }
            Theme | Lang => {
                if act == Theme {
                    self.light = !self.light
                } else {
                    self.fa = !self.fa
                }
                let _ = std::fs::write(dir().join("settings"), [self.light as u8, self.fa as u8]);
            }
            Scroll(d) => {
                self.scroll = self
                    .scroll
                    .saturating_add_signed(d as isize)
                    .min(fx::NAMES.len() - 1)
            }
            TimelineScroll(d) => {
                self.timeline_first = self
                    .timeline_first
                    .saturating_add_signed(d as isize)
                    .min(self.p.len().saturating_sub(1));
            }
            Files(d) => {
                self.files = self
                    .files
                    .saturating_add_signed(d as isize)
                    .min(self.p.len().saturating_sub(3))
            }
            _ if self.p.is_empty() => (),
            Track(j) if j < self.p.len() => {
                self.idx = j;
                self.refresh(true)
            }
            Clear | Close => {
                self.remember();
                if act == Clear {
                    self.p.clear()
                } else {
                    self.p.remove(i);
                }
                self.changed(true)
            }
            Play if self.p.len() > 1 && a == b => {
                let position = if self.cursor == 0 {
                    0
                } else {
                    self.p[i].offset + self.cursor
                };
                self.play(self.p.clone(), false, position, true);
            }
            Play => {
                let (start, end) = if a != b {
                    (a, b)
                } else {
                    (
                        if self.cursor >= self.len() {
                            0
                        } else {
                            self.cursor
                        },
                        self.len(),
                    )
                };
                let mut track = self.p[i].region(start, end);
                track.gain = self.p[i].gain;
                self.play(vec![track], false, start, false)
            }
            Act::All => {
                self.a = 0;
                self.b = self.len();
                self.cursor = 0
            }
            Copy | Cut | Delete if a < b => {
                if act != Delete {
                    self.clip = self.p[i].slice(a, b)
                }
                if act != Copy {
                    self.replace(a, b, &[])
                }
            }
            Paste if !self.clip.is_empty() => {
                let (a, b) = if a == b {
                    (self.cursor, self.cursor)
                } else {
                    (a, b)
                };
                self.replace(a, b, &self.clip.clone())
            }
            Join if self.p.len() > 1 => {
                let j = (i + 1) % self.p.len();
                self.replace(self.len(), self.len(), &self.p[j].clips.clone())
            }
            Spec => {
                self.spec = !self.spec;
                self.refresh(false)
            }
            In | Out | Fit => {
                let n = self.len();
                self.span = match act {
                    In => (self.span / 2).max(256),
                    Out => self.span * 2,
                    _ => n,
                }
                .min(n);
                self.start = self.cursor.saturating_sub(self.span / 2).min(n - self.span);
                self.refresh(false)
            }
            Effect(id) => {
                self.fx = Some(id);
                self.whole = false;
                self.level = self.levels[id];
            }
            LevelStep(d) if self.fx.is_some() => {
                self.set_level(self.level.saturating_add_signed(d as i32));
            }
            Cancel => self.fx = None,
            Whole => self.whole = !self.whole,
            Apply | Preview if self.fx.is_some() && self.len() > 0 => {
                let (a, b) = self.range();
                let t = self.p[i].region(a, b);
                let (id, x, eq) = (self.fx.unwrap(), self.level, self.eq);
                self.job(act, move || {
                    fx::apply(&t, id, x, eq).map(|t| Event::EffectDone(t, act == Preview))
                })
            }
            Mute | Offset(_) => {
                self.remember();
                let t = &mut self.p[i];
                if let Offset(d) = act {
                    t.offset = t
                        .offset
                        .saturating_add_signed(d as i64 * 4800)
                        .min(RATE * 86400)
                } else {
                    t.mute = !t.mute
                }
                self.changed(false)
            }
            Act::Listen => self.play(self.p.clone(), false, 0, true),
            _ => (),
        }
    }
    pub fn timeline_span(&self) -> u64 {
        if let Some(drag) = &self.track_move {
            return drag.span;
        }
        let end = self.p.iter().map(|t| t.offset + t.len()).max().unwrap_or(0);
        end + (end / 5).max(RATE)
    }
    pub fn begin_track_move(&mut self, index: usize, x: i32, width: i32, fine: bool) {
        if self.busy || self.recording || index >= self.p.len() {
            return;
        }
        self.interrupt_playback();
        let span = self.timeline_span();
        let scale = span as f64 / f64::from(width.max(1));
        self.track_move = Some(TrackMove {
            index,
            origin_x: x,
            span,
            offset: self.p[index].offset,
            frames_per_pixel: if fine {
                scale.min(RATE as f64 / 1000.)
            } else {
                scale
            },
            changed: false,
        });
    }
    pub fn move_track_to(&mut self, x: i32) {
        let Some(drag) = &self.track_move else {
            return;
        };
        let index = drag.index;
        let delta = (f64::from(x - drag.origin_x) * drag.frames_per_pixel).round() as i64;
        let offset = drag.offset.saturating_add_signed(delta).min(RATE * 86400);
        if self.p[index].offset == offset {
            return;
        }
        if !drag.changed {
            self.remember();
            self.track_move.as_mut().unwrap().changed = true;
        }
        self.p[index].offset = offset;
    }
    pub fn finish_track_move(&mut self) {
        if self.track_move.take().is_some_and(|d| d.changed) {
            self.changed(false);
        }
    }
    fn set_level(&mut self, value: u32) {
        self.level = value.clamp(1, 100);
        if let Some(id) = self.fx {
            self.levels[id] = self.level;
        }
    }
    pub fn drag(&mut self, act: Act, x: f32, anchor: &mut Option<u64>) {
        let x = x.clamp(0., 1.);
        if act == Volume {
            self.state.volume.store((100. * x).round() as u32, Relaxed);
            return;
        }
        if self.busy || self.recording || self.p.is_empty() {
            return;
        }
        if !matches!(act, Gain | TrackGain(_)) {
            self.interrupt_playback();
        }
        match act {
            Wave => {
                let f = self.start + (self.span as f64 * x as f64).round() as u64;
                let a = *anchor.get_or_insert(f);
                self.a = a.min(f);
                self.b = a.max(f);
                self.cursor = f;
            }
            Overview => {
                self.start = ((self.len() as f64 * x as f64) as u64)
                    .saturating_sub(self.span / 2)
                    .min(self.len() - self.span);
                self.refresh(false)
            }
            Level => self.set_level((100. * x).round() as u32),
            Eq(j) => self.eq[j] = (x * 30. - 15.).round() as i32,
            Gain | TrackGain(_) => {
                let i = if let TrackGain(i) = act { i } else { self.idx };
                if self.p.get(i).is_none_or(|t| t.gain == x * 2.) {
                    return;
                }
                if anchor.is_none() {
                    self.remember();
                    *anchor = Some(0)
                }
                let gain = x * 2.;
                self.p[i].gain = gain;
                if self.playing && (self.mix || i == self.idx) {
                    if let Some(level) = self.state.gains.get(if self.mix { i } else { 0 }) {
                        level.store(gain.to_bits(), Relaxed);
                    }
                }
            }
            _ => (),
        }
    }
}
