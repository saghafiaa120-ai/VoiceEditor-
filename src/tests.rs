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
    e.act(Act::Clear, None);
    assert!(e.p.is_empty());
    Ok(())
}
#[test]
#[ignore = "uses the default Windows audio devices"]
fn devices() -> R<()> {
    use crate::device::*;
    let (_f, mut t) = tone()?;
    t.gain = 0.;
    let state = Transport::default();
    stream(false, vec![t], &state)?;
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
        stream(true, vec![], &state)
    })?
    .unwrap();
    let _temp = Temp(rec.clips[0].path.clone());
    assert!(rec.len() > 0);
    Ok(())
}
