use super::*;
use std::path::Path;
#[test]
fn native_items_in_both_languages() {
    let mut e = Editor::default();
    for fa in [false, true] {
        e.fa = fa;
        for (index, size) in [6, 8, 6, 21, 8, 1].into_iter().enumerate() {
            let items = entries(index);
            assert_eq!(items.len(), size);
            unsafe {
                let menu = make_menu(&e, &items);
                assert!(!menu.is_null());
                assert_eq!(GetMenuItemCount(menu), size as i32);
                for (i, &(command, en, fa_text)) in items.iter().enumerate() {
                    let id = GetMenuItemID(menu, i as i32);
                    assert_eq!(id, i as u32 + 1);
                    assert_eq!(items[id as usize - 1].0, command);
                    let mut buf = [0u16; 256];
                    let n = GetMenuStringW(menu, id, buf.as_mut_ptr(), 256, MF_BYCOMMAND);
                    assert!(n > 0);
                    let label = String::from_utf16_lossy(&buf[..n as usize]);
                    assert!(
                        label.starts_with(if fa {
                            fa_text
                        } else {
                            en.split("    ").next().unwrap()
                        }),
                        "{label}"
                    );
                    let expected = matches!(command, Open | AddMusic | Load | Theme | Lang | Help);
                    assert_eq!(
                        GetMenuState(menu, id, MF_BYCOMMAND) & MF_GRAYED == 0,
                        expected,
                        "{command:?}"
                    );
                }
                assert_ne!(DestroyMenu(menu), 0);
            }
        }
    }
}
#[test]
fn menu_state_and_file_types() {
    let mut e = Editor::default();
    e.p.push(crate::audio::Track {
        name: "test".into(),
        clips: vec![Clip {
            path: fresh(),
            start: 0,
            len: 10,
        }],
        gain: 1.,
        offset: 0,
        mute: false,
        background: false,
        duck: false,
    });
    for a in [Cut, Delete, Copy, Offset(-1), Join, Duck, Redo, Undo, Paste] {
        assert_ne!(menu_flags(&e, a) & MF_GRAYED, 0, "{a:?}")
    }
    for a in [
        All,
        Offset(1),
        Close,
        Export,
        Mix,
        Clear,
        Save,
        Background,
        Listen,
        Spec,
    ] {
        assert_eq!(menu_flags(&e, a) & MF_GRAYED, 0, "{a:?}")
    }
    e.a = 1;
    e.b = 7;
    e.spec = true;
    e.fx = Some(3);
    for a in [Copy, Cut, Delete] {
        assert_eq!(menu_flags(&e, a) & MF_GRAYED, 0)
    }
    e.p[0].background = true;
    e.p[0].duck = true;
    e.p[0].mute = true;
    for a in [Spec, Effect(3), Mute, Background, Duck] {
        assert_ne!(menu_flags(&e, a) & MF_CHECKED, 0, "{a:?}")
    }
    for a in [Mix, Listen] {
        assert_ne!(menu_flags(&e, a) & MF_GRAYED, 0)
    }
    for a in [Save, Load] {
        assert!(valid_extension(a, Path::new("آزمون.VE")));
        assert!(!valid_extension(a, Path::new("sample.wav")));
    }
    for a in [Export, Mix] {
        assert!(!valid_extension(a, Path::new("sample.ve")));
        for ext in ["wav", "MP3", "OGG", "Flac", "AAC", "m4a"] {
            assert!(valid_extension(a, Path::new(&format!("آزمون.{ext}"))))
        }
    }
    for a in [Open, Load, Save, Export, AddMusic, Mix] {
        assert_ne!(dialog_title(a, false), dialog_title(a, true))
    }
}

#[test]
fn ctrl_z_dispatches_undo() {
    unsafe {
        // This message-only window and keyboard state belong to the test thread.
        let hwnd = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!hwnd.is_null());
        let mut keys = [0u8; 256];
        assert_ne!(GetKeyboardState(keys.as_mut_ptr()), 0);
        let mut pressed = keys;
        pressed[VK_CONTROL as usize] = 0x80;
        assert_ne!(SetKeyboardState(pressed.as_ptr()), 0);
        let mut command = None;
        App::default().event(hwnd, WM_KEYDOWN, b'Z' as usize, 0, &mut command);
        SetKeyboardState(keys.as_ptr());
        DestroyWindow(hwnd);
        assert_eq!(command, Some(Undo));
    }
}
