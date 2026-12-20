use crate::{
    audio::*,
    editor::{Act, Editor},
    ui::*,
};
use std::{fs, ptr::null_mut, time::Duration};
use windows_sys::Win32::Graphics::Gdi::*;
fn tone() -> R<(Temp, Track)> {
    fs::create_dir_all(dir())?;
    let file = Temp(fresh());
    let mut c = ff();
    c.args(["-f", "lavfi", "-i", "sine=frequency=620:duration=1"]);
    run(raw(&mut c).arg(&file.0))?;
    let t = Track::new(file.0.clone(), "voice_sample.wav".into())?;
    Ok((file, t))
}
#[test]
fn formats_and_recovery() -> R<()> {
    let (_f, t) = tone()?;
    let project = Temp(fresh().with_extension("ve"));
    save(&vec![t.clone()], &project.0)?;
    assert_eq!(load(&project.0)?, vec![t.clone()]);
    for ext in ["wav", "mp3", "ogg", "aac", "flac", "m4a"] {
        let dst = Temp(fresh().with_extension(ext));
        export(vec![t.clone()], &dst.0)?;
        let imported = import(&dst.0)?;
        let _media = Temp(imported.clips[0].path.clone());
        assert!(
            imported.len().abs_diff(RATE) < 4096,
            "{ext} {}",
            imported.len()
        );
    }
    Ok(())
}
#[test]
fn workspace() -> R<()> {
    let (_f, t) = tone()?;
    let mut e = Editor::default();
    e.p.push(t);
    e.refresh(true);
    for _ in 0..500 {
        e.poll();
        if !e.analyzing {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!e.view.peaks.is_empty());
    let mut anchor = None;
    e.drag(Act::Wave, 0.25, &mut anchor);
    e.drag(Act::Wave, 0.75, &mut anchor);
    assert_eq!(e.range(), (12000, 36000));
    for (i, p) in e.view.peaks.iter_mut().enumerate() {
        let f = i as f32;
        *p = [0.1 + (f * 0.053).sin().abs() * 0.61 * (f * 0.43).cos().abs(); 2]
    }
    for fa in [false, true] {
        e.fa = fa;
        e.light = fa;
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: 1360,
                    biHeight: -800,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bits.is_null());
            let old = SelectObject(dc, bmp);
            let mut c = Canvas::new(dc, None, fa);
            c.draw(
                &e,
                1360,
                800,
                windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW(
                    windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null_mut()),
                    1usize as _,
                ),
            );
            assert!(c.hits.iter().any(|b| b.0 == Act::Wave));
            GdiFlush();
            let data = std::slice::from_raw_parts(bits.cast::<u8>(), 1360 * 800 * 4);
            let dest = Temp(fresh());
            fs::write(&dest.0, data)?;
            let mut c = ff();
            c.args(["-f", "rawvideo", "-pix_fmt", "bgra", "-s", "1360x800", "-i"])
                .arg(&dest.0)
                .args([
                    "-vf",
                    "format=rgb24",
                    if fa { "target/fa.png" } else { "target/en.png" },
                ]);
            run(&mut c)?;
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
    }
    for index in 0..crate::fx::NAMES.len() {
        e.act(Act::Effect(index), None);
        assert_eq!(e.fx, Some(index));
        e.drag(Act::Level, 0.42, &mut None);
        assert_eq!(e.level, 42);
        assert_eq!(e.range(), (12000, 36000));
        e.act(Act::Whole, None);
        assert_eq!(e.range(), (0, 48000));
        e.act(Act::Cancel, None);
    }
    for j in 0..3 {
        e.drag(Act::Eq(j), 0.8, &mut None);
        assert_eq!(e.eq[j], 9);
    }
    e.act(Act::Scroll(4), None);
    assert_eq!(e.scroll, 4);
    e.act(Act::Scroll(-4), None);
    e.act(Act::In, None);
    assert_eq!(e.span, 24000);
    e.drag(Act::Overview, 0., &mut None);
    assert_eq!(e.start, 0);
    e.act(Act::Out, None);
    e.act(Act::Fit, None);
    assert_eq!(e.span, 48000);
    e.act(Act::Spec, None);
    assert!(e.spec);
    e.act(Act::Spec, None);
    e.act(Act::Lang, None);
    e.act(Act::Theme, None);
    assert!(!e.fa && !e.light);
    e.drag(Act::Gain, 0.25, &mut None);
    assert_eq!(e.p[0].gain, 0.5);
    e.drag(Act::Volume, 0., &mut None);
    assert_eq!(e.state.volume.load(std::sync::atomic::Ordering::Relaxed), 0);
    e.act(Act::Copy, None);
    e.act(Act::Cut, None);
    assert_eq!(e.len(), 24000);
    e.act(Act::Paste, None);
    assert_eq!(e.len(), 48000);
    e.act(Act::Delete, None);
    assert_eq!(e.len(), 24000);
    e.act(Act::Undo, None);
    assert_eq!(e.len(), 48000);
    e.act(Act::Redo, None);
    assert_eq!(e.len(), 24000);
    e.act(Act::All, None);
    e.act(Act::Delete, None);
    assert_eq!(e.len(), 0);
    e.act(Act::Paste, None);
    assert_eq!(e.len(), 24000);
    e.p.push(e.p[0].clone());
    e.act(Act::Join, None);
    assert_eq!(e.len(), 48000);
    e.act(Act::Track(1), None);
    e.act(Act::Offset(1), None);
    e.act(Act::Mute, None);
    assert!(e.p[1].mute);
    assert_eq!(e.p[1].offset, 4800);
    e.act(Act::Effect(7), None);
    e.act(Act::Whole, None);
    e.act(Act::Cancel, None);
    e.act(Act::Close, None);
    assert_eq!(e.p.len(), 1);
    assert_eq!(load(&dir().join("autosave.ve"))?, e.p);
    let wait = |e: &mut Editor| {
        for _ in 0..1000 {
            e.poll();
            if !e.busy && !e.playing {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("job timed out")
    };
    let song = Temp(fresh().with_extension("wav"));
    export(vec![e.p[0].region(0, 12000)], &song.0)?;
    e.import_files(vec![song.0.clone(), song.0.clone()], true);
    assert!(e.busy && e.processing == Act::AddMusic);
    wait(&mut e);
    assert_eq!(e.p.len(), 3);
    assert!(e.p[1..].iter().all(|t| t.background && t.duck));
    e.state
        .volume
        .store(0, std::sync::atomic::Ordering::Relaxed);
    e.act(Act::Play, None);
    assert!(e.mix && e.playing);
    let initial = e.p.clone();
    let mut gain_drag = None;
    e.drag(Act::TrackGain(1), 0.3, &mut gain_drag);
    e.drag(Act::TrackGain(1), 0.4, &mut gain_drag);
    assert!(e.playing);
    assert_eq!(
        f32::from_bits(e.state.gains[1].load(std::sync::atomic::Ordering::Relaxed)),
        0.8
    );
    assert_eq!(e.p[2], initial[2]);
    e.changed(false);
    e.act(Act::Stop, None);
    wait(&mut e);
    e.begin_track_move(2, 300, 500, true);
    e.move_track_to(311);
    e.move_track_to(325);
    e.finish_track_move();
    assert_eq!(e.p[2].offset, RATE * 25 / 1000);
    assert_eq!(e.p[0], initial[0]);
    assert_eq!(load(&dir().join("autosave.ve"))?, e.p);
    e.act(Act::Undo, None);
    assert_eq!(e.p[2].offset, 0);
    assert_eq!(e.p[1].gain, 0.8);
    e.act(Act::Undo, None);
    assert_eq!(e.p, initial);
    e.act(Act::Undo, None);
    assert_eq!(e.p.len(), 1);
    e.act(Act::AddMusic, Some(song.0.clone()));
    wait(&mut e);
    assert_eq!(e.idx, 1);
    let music = Temp(e.p[1].clips[0].path.clone());
    assert!(music.0.is_file());
    assert!(e.p[1].background && e.p[1].duck);
    assert_eq!(e.p[1].gain, 0.25);
    e.act(Act::Duck, None);
    assert!(!e.p[1].duck);
    e.act(Act::Background, None);
    assert!(!e.p[1].background);
    e.act(Act::Undo, None);
    assert!(e.p[1].background);
    e.act(Act::Duck, None);
    assert_eq!(load(&dir().join("autosave.ve"))?, e.p);
    let merged = Temp(fresh().with_extension("wav"));
    e.act(Act::Mix, Some(merged.0.clone()));
    wait(&mut e);
    let mixed = import(&merged.0)?;
    let _raw = Temp(mixed.clips[0].path.clone());
    assert_eq!(mixed.len(), 48000);
    e.act(Act::Close, None);
    let project = Temp(fresh().with_extension("ve"));
    e.act(Act::Save, Some(project.0.clone()));
    wait(&mut e);
    assert_eq!(load(&project.0)?, e.p);
    for command in [Act::Export, Act::Mix] {
        let file = Temp(fresh().with_extension("wav"));
        e.act(command, Some(file.0.clone()));
        wait(&mut e);
        assert!(file.0.metadata()?.len() > 380000);
    }
    e.act(Act::Clear, None);
    e.act(Act::Load, Some(project.0.clone()));
    wait(&mut e);
    assert_eq!(e.len(), 48000);
    e.act(Act::Effect(7), None);
    e.act(Act::LevelStep(-1), None);
    let level = e.level;
    e.act(Act::Cancel, None);
    e.act(Act::Effect(7), None);
    assert_eq!(e.level, level);
    e.a = 12000;
    e.b = 36000;
    e.cursor = e.a;
    let before = e.p.clone();
    e.act(Act::Preview, None);
    assert!(e.busy && e.processing == Act::Preview);
    for _ in 0..1000 {
        e.poll();
        if e.playing {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(e.playing);
    assert_eq!(e.p, before);
    e.act(Act::Apply, None);
    wait(&mut e);
    assert_ne!(e.p, before);
    e.act(Act::Undo, None);
    assert_eq!(e.p, before);
    assert_eq!((e.a, e.b, e.cursor), (12000, 36000, 12000));
    e.act(Act::Redo, None);
    assert_ne!(e.p, load(&project.0)?);
    let _edited = Temp(e.p[0].clips[0].path.clone());
    e.act(Act::Clear, None);
    assert!(e.p.is_empty());
    Ok(())
}
#[test]
fn button_layout() {
    let mut e = Editor::default();
    let mut track = Track {
        name: "music.wav".into(),
        clips: vec![Clip {
            path: fresh(),
            start: 0,
            len: 48000,
        }],
        gain: 0.25,
        mute: false,
        offset: 0,
        background: true,
        duck: true,
    };
    e.p.push(track.clone());
    track.background = false;
    e.p.push(track);
    e.span = 48000;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        for (w, h) in [(1004, 650), (1360, 800), (1920, 1400)] {
            for fa in [false, true] {
                e.fa = fa;
                let mut seen = Vec::new();
                let mut c = Canvas::new(dc, None, fa);
                e.fx = None;
                for offset in (0..crate::fx::NAMES.len()).step_by(effect_rows(h)) {
                    e.scroll = offset;
                    c.hits.clear();
                    c.draw(&e, w, h, null_mut());
                    for &Hit(a, x, y, b, d) in &c.hits {
                        assert!(
                            b > 0 && d > 0 && x >= 0 && y >= 0 && x + b <= w && y + d <= h,
                            "{a:?} outside {w}x{h}"
                        );
                        let top = c
                            .hits
                            .iter()
                            .rev()
                            .find(|r| r.contains(x + b / 2, y + d / 2))
                            .unwrap();
                        assert_eq!(a, top.0, "obscured button at {w}x{h}");
                        seen.push(a);
                    }
                }
                for i in 0..crate::fx::NAMES.len() {
                    assert!(seen.contains(&Act::Effect(i)))
                }
                for a in [
                    Act::AddMusic,
                    Act::Background,
                    Act::Duck,
                    Act::Listen,
                    Act::Mix,
                    Act::Play,
                    Act::Record,
                    Act::Export,
                    Act::Save,
                    Act::In,
                    Act::Out,
                    Act::Undo,
                    Act::Redo,
                    Act::Copy,
                    Act::Paste,
                    Act::Cut,
                ] {
                    assert!(seen.contains(&a), "{a:?}")
                }
                let &Hit(_, x, y, width, height) =
                    c.hits.iter().find(|r| r.0 == Act::Play).unwrap();
                assert!(!seen.contains(&Act::Stop));
                e.playing = true;
                c.hits.clear();
                c.draw(&e, w, h, null_mut());
                assert!(c
                    .hits
                    .iter()
                    .any(|r| r.0 == Act::Stop && r.contains(x + width / 2, y + height / 2)));
                assert!(!c.hits.iter().any(|r| r.0 == Act::Play));
                e.playing = false;
                e.fx = Some(1);
                c.hits.clear();
                c.draw(&e, w, h, null_mut());
                for a in [
                    Act::Cancel,
                    Act::Apply,
                    Act::Preview,
                    Act::Whole,
                    Act::Eq(0),
                    Act::Eq(1),
                    Act::Eq(2),
                    Act::Level,
                ] {
                    let &Hit(_, x, y, b, d) = c.hits.iter().find(|r| r.0 == a).unwrap();
                    assert_eq!(
                        c.hits
                            .iter()
                            .rev()
                            .find(|r| r.contains(x + b / 2, y + d / 2))
                            .unwrap()
                            .0,
                        a
                    );
                }
            }
        }
        DeleteDC(dc);
    }
}
#[test]
#[ignore = "uses the default Windows audio devices"]
fn devices() -> R<()> {
    use crate::device::*;
    let (_f, mut t) = tone()?;
    t.gain = 0.;
    let mut e = Editor::default();
    e.p.push(t.clone());
    e.drag(Act::Volume, 0., &mut None);
    let before = e.p.clone();
    for a in [Act::Listen, Act::Play, Act::Preview] {
        if a == Act::Preview {
            e.act(Act::Effect(7), None);
        }
        e.act(a, None);
        for _ in 0..1000 {
            e.poll();
            if e.playing && e.state.frame.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(e.playing, "{:?} {}", a, e.status);
        e.act(Act::Pause, None);
        assert!(e.state.pause.load(std::sync::atomic::Ordering::Relaxed));
        e.act(Act::Play, None);
        assert!(!e.state.pause.load(std::sync::atomic::Ordering::Relaxed));
        e.act(Act::Stop, None);
        for _ in 0..500 {
            e.poll();
            if !e.playing {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!e.playing);
        assert_eq!(e.p, before);
    }
    let state = Transport::default();
    stream(false, vec![t], 0, &state)?;
    assert_eq!(state.frame.load(std::sync::atomic::Ordering::Relaxed), RATE);
    let state = Transport::default();
    let rec = std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..120 {
                if state.frame.load(std::sync::atomic::Ordering::Relaxed) >= 12000 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            state.stop.store(true, std::sync::atomic::Ordering::Relaxed)
        });
        stream(true, vec![], 0, &state)
    })?
    .unwrap();
    let _temp = Temp(rec.clips[0].path.clone());
    assert!(rec.len() > 0);
    Ok(())
}
#[test]
fn bundled_ui_font_covers_persian_and_english() {
    assert!(ui_fonts_ready());
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        for (face, weight, text) in [
            ("Vazirmatn", 400, "Voice Editor 0123456789"),
            ("Vazirmatn SemiBold", 600, "فارسی و انگلیسی"),
        ] {
            let f = CreateFontW(
                -18,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                0,
                wide(face).as_ptr(),
            );
            assert!(!f.is_null());
            let old = SelectObject(dc, f);
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(dc, buf.len() as i32, buf.as_mut_ptr());
            assert!(n > 0);
            let actual = String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]);
            assert_eq!(actual, face);
            let chars: Vec<u16> = text.encode_utf16().collect();
            let mut glyphs = vec![0u16; chars.len()];
            let count = GetGlyphIndicesW(
                dc,
                chars.as_ptr(),
                chars.len() as i32,
                glyphs.as_mut_ptr(),
                GGI_MARK_NONEXISTING_GLYPHS,
            );
            assert_eq!(count as usize, glyphs.len());
            assert!(
                glyphs.iter().all(|&g| g != 0xffff),
                "{face} is missing a glyph in {text}"
            );
            SelectObject(dc, old);
            DeleteObject(f);
        }
        DeleteDC(dc);
    }
}
