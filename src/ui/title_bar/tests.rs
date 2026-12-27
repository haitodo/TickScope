use super::*;
use crate::ui::test_support::{headless_app, run_headless};

#[test]
fn rendered_controls_stay_clickable_and_leave_room_for_dragging() {
    for replay in [false, true] {
        let ctx = egui::Context::default();
        let mut app = headless_app().with_is_replay(replay);
        if replay {
            app = app.with_trade_store(Default::default());
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 500.0))),
            ..Default::default()
        };
        let _ = run_headless(&ctx, input.clone(), |ui| app.render_ui(ui));
        let out = run_headless(&ctx, input, |ui| app.render_ui(ui));
        let layout = CAPTION.get().unwrap();
        assert_eq!(layout.height, 32.0);
        let size = RECT {
            right: 800,
            bottom: 500,
            ..Default::default()
        };
        let hit = |x, y| layout.hit(POINT { x, y }, size, false);
        let mut controls = Vec::new();
        for s in &out.shapes {
            if let egui::Shape::Text(text) = &s.shape {
                let rect = Rect::from_min_size(text.pos, text.galley.size());
                if rect.center().y >= layout.height {
                    continue;
                }
                let label = text.galley.text().trim();
                if matches!(label, "TickScope" | "REPLAY") {
                    continue;
                }
                assert!(rect.right() < 800.0 - BUTTONS_WIDTH, "{label}");
                assert_eq!(hit(rect.center().x as i32, 16), HTCLIENT, "{label}");
                controls.push(label);
            }
        }
        assert!(controls.contains(&"設定"));
        assert!(controls.contains(&"最前面"));
        assert!(controls.iter().any(|s| s.contains("ブローカー")));
        assert_eq!(controls.contains(&"取引表示"), replay);
        assert_eq!(controls.contains(&"決済履歴"), replay);
        assert_eq!(controls.iter().any(|s| s.contains("MT5")), !replay);
        assert_eq!(hit(335, 16), HTCAPTION);
        assert_eq!(hit(335, 35), HTCLIENT);
    }
}

#[test]
fn split_mt5_launch_button_stays_clickable_and_preserves_drag_area_at_min_width() {
    use crate::runtime::TerminalProcessStatus;

    let ctx = egui::Context::default();
    let mut app = headless_app();
    app.mt5_launch_targets = vec![1, 2, 3];
    for id in [1, 2, 3] {
        app.terminal_manager
            .set_status_for_test(id, TerminalProcessStatus::Stopped);
    }
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 500.0))),
        ..Default::default()
    };
    let _ = run_headless(&ctx, input.clone(), |ui| app.render_ui(ui));
    let out = run_headless(&ctx, input, |ui| app.render_ui(ui));
    let layout = CAPTION.get().unwrap();
    let size = RECT {
        right: 800,
        bottom: 500,
        ..Default::default()
    };
    let hit = |x, y| layout.hit(POINT { x, y }, size, false);

    let launch_rect = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(text)
                if text.pos.y < layout.height && text.galley.text().trim() == "MT5起動 (3)" =>
            {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            _ => None,
        })
        .expect("split MT5 launch button should render");

    assert!(launch_rect.right() < 800.0 - BUTTONS_WIDTH);
    assert_eq!(hit(launch_rect.center().x as i32, 16), HTCLIENT);
    assert_eq!(hit((launch_rect.right() + 18.0) as i32, 16), HTCLIENT);
    assert_eq!(hit(335, 16), HTCAPTION);
}

#[test]
fn windows_hit_targets_scale_with_the_display() {
    assert_eq!(button_command(HTMAXBUTTON, true), Some(SC_RESTORE));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let layout = Caption {
            pixels_per_point: scale,
            height: 32.0,
            broker: egui::Rangef::new(100.0, 235.0),
            actions_width: 340.0,
        };
        let px = |v: i32| (v as f32 * scale).round() as i32;
        let size = RECT {
            right: px(800),
            bottom: px(500),
            ..Default::default()
        };
        let hit = |x, y, zoomed| layout.hit(POINT { x: px(x), y: px(y) }, size, zoomed);
        for (x, code) in [
            (15, HTSYSMENU),
            (102, HTCLIENT),
            (355, HTCAPTION),
            (618, HTCLIENT),
            (685, HTMINBUTTON),
            (731, HTMAXBUTTON),
            (777, HTCLOSE),
        ] {
            assert_eq!(hit(x, 16, false), code);
            assert_eq!(hit(x, 16, true), code);
        }
        for (x, y, code) in [
            (0, 0, HTTOPLEFT),
            (799, 0, HTTOPRIGHT),
            (0, 499, HTBOTTOMLEFT),
            (799, 499, HTBOTTOMRIGHT),
            (0, 60, HTLEFT),
            (799, 60, HTRIGHT),
            (400, 0, HTTOP),
            (400, 499, HTBOTTOM),
        ] {
            assert_eq!(hit(x, y, false), code);
            assert_ne!(hit(x, y, true), code);
        }
        assert_eq!(hit(799, 0, true), HTCLOSE);
    }
}

#[test]
fn native_click_requires_release_on_the_same_window_button() {
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    // A hidden test window exercises real Win32 routing at negative screen coordinates.
    // Consume commands from our own queue without executing them on a desktop window.
    unsafe {
        let class = windows_sys::core::w!("STATIC");
        let hwnd = CreateWindowExW(
            0,
            class,
            std::ptr::null(),
            WS_OVERLAPPEDWINDOW,
            -1600,
            -900,
            1100,
            750,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        assert!(crate::ui::dpi::install_window_hook(hwnd as isize));
        CAPTION.set(Some(Caption {
            pixels_per_point: 1.0,
            height: 32.,
            broker: egui::Rangef::new(92., 228.),
            actions_width: 339.,
        }));
        let mut size = RECT::default();
        GetClientRect(hwnd, &mut size);
        for (distance, code, command) in [
            (115, HTMINBUTTON, SC_MINIMIZE),
            (69, HTMAXBUTTON, SC_MAXIMIZE),
            (23, HTCLOSE, SC_CLOSE),
        ] {
            let x = size.right - distance;
            let mut point = POINT { x, y: 16 };
            ClientToScreen(hwnd, &mut point);
            let pack = |x: i32, y: i32| (x as u16 as isize) | ((y as u16 as isize) << 16);
            let coords = pack(point.x, point.y);
            assert_eq!(SendMessageW(hwnd, WM_NCHITTEST, 0, coords), code as isize);
            for release in [x, x - 65, size.right + 50] {
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, code as usize, coords);
                assert_eq!(GetCapture(), hwnd);
                SendMessageW(hwnd, WM_LBUTTONUP, 0, pack(release, 16));
                assert_ne!(GetCapture(), hwnd);
                let mut msg = MSG::default();
                let posted =
                    PeekMessageW(&mut msg, hwnd, WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE) != 0;
                assert_eq!(posted, release == x);
                if posted {
                    assert_eq!(msg.wParam, command as usize)
                }
            }
        }
        DestroyWindow(hwnd);
        assert!(CAPTION.get().is_none());
    }
}
