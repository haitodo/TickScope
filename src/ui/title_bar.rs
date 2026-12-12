//! Windows still owns moving, resizing, the system menu and caption button
//! actions. egui draws the frame and tells Win32 which areas contain widgets.
use super::style;
use egui::{pos2, vec2, Color32, Rect, Stroke, StrokeKind};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{InvalidateRect, ScreenToClient},
    UI::{
        Input::KeyboardAndMouse::{
            GetCapture, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT,
            TRACKMOUSEEVENT,
        },
        WindowsAndMessaging::*,
    },
};

const BUTTON_WIDTH: f32 = 46.0;
pub(super) const BUTTONS_WIDTH: f32 = 3.0 * BUTTON_WIDTH;

#[derive(Clone, Copy)]
struct Caption {
    pixels_per_point: f32,
    height: f32,
    broker: egui::Rangef,
    actions_width: f32,
}

// The one dashboard HWND and its egui render pass share the event-loop thread.
thread_local! {
    static CAPTION: Cell<Option<Caption>> = const { Cell::new(None) };
    static PRESSED: Cell<u32> = const { Cell::new(HTNOWHERE) };
    static HOVERED: Cell<u32> = const { Cell::new(HTNOWHERE) };
}

impl Caption {
    fn hit(self, pt: POINT, size: RECT, maximized: bool) -> u32 {
        if pt.x < 0 || pt.y < 0 || pt.x >= size.right || pt.y >= size.bottom {
            return HTNOWHERE;
        }
        let x = pt.x as f32 / self.pixels_per_point;
        let y = pt.y as f32 / self.pixels_per_point;
        let right = (size.right - pt.x) as f32 / self.pixels_per_point;
        let bottom = (size.bottom - pt.y) as f32 / self.pixels_per_point;
        if !maximized {
            const EDGE: f32 = 4.0;
            match (x < EDGE, right <= EDGE, y < EDGE, bottom <= EDGE) {
                (true, _, true, _) => return HTTOPLEFT,
                (_, true, true, _) => return HTTOPRIGHT,
                (true, _, _, true) => return HTBOTTOMLEFT,
                (_, true, _, true) => return HTBOTTOMRIGHT,
                (true, _, _, _) => return HTLEFT,
                (_, true, _, _) => return HTRIGHT,
                (_, _, true, _) => return HTTOP,
                (_, _, _, true) => return HTBOTTOM,
                _ => {}
            }
        }
        if y >= self.height {
            HTCLIENT
        } else if right <= BUTTON_WIDTH {
            HTCLOSE
        } else if right <= 2.0 * BUTTON_WIDTH {
            HTMAXBUTTON
        } else if right <= BUTTONS_WIDTH {
            HTMINBUTTON
        } else if right <= self.actions_width || self.broker.contains(x) {
            HTCLIENT
        } else if x < 26.0 {
            HTSYSMENU
        } else {
            HTCAPTION
        }
    }
}

// Non-client coordinates are signed screen positions. During mouse capture
// the same pointer is reported in client coordinates instead.
unsafe fn target(hwnd: HWND, lparam: isize, screen: bool) -> Option<u32> {
    let caption = CAPTION.get()?;
    let mut pt = POINT {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let mut size = RECT::default();
    if (screen && ScreenToClient(hwnd, &mut pt) == 0) || GetClientRect(hwnd, &mut size) == 0 {
        return None;
    }
    Some(caption.hit(pt, size, IsZoomed(hwnd) != 0))
}

fn button_command(code: u32, maximized: bool) -> Option<u32> {
    match code {
        HTMINBUTTON => Some(SC_MINIMIZE),
        HTMAXBUTTON if maximized => Some(SC_RESTORE),
        HTMAXBUTTON => Some(SC_MAXIMIZE),
        HTCLOSE => Some(SC_CLOSE),
        _ => None,
    }
}

/// Let Windows handle caption drags, double-clicks, snap layouts and the
/// system menu. Our three painted buttons use the standard system commands.
pub(super) unsafe fn window_message(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    match msg {
        WM_NCHITTEST => return target(hwnd, lparam, true).map(|code| code as isize),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button_command(wparam as u32, false).is_some() => {
            SetCapture(hwnd);
            if GetCapture() == hwnd {
                PRESSED.set(wparam as u32);
                return Some(0);
            }
        }
        WM_LBUTTONUP if PRESSED.get() != HTNOWHERE => {
            let pressed = PRESSED.replace(HTNOWHERE);
            let released = target(hwnd, lparam, false);
            ReleaseCapture();
            if released == Some(pressed) {
                if let Some(cmd) = button_command(pressed, IsZoomed(hwnd) != 0) {
                    PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
                }
            }
            return Some(0);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => PRESSED.set(HTNOWHERE),
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => {
            let hovered = match wparam as u32 {
                code @ (HTMINBUTTON | HTMAXBUTTON | HTCLOSE) if msg == WM_NCMOUSEMOVE => code,
                _ => HTNOWHERE,
            };
            if HOVERED.replace(hovered) != hovered {
                if hovered != HTNOWHERE {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_NONCLIENT | TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    });
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        WM_NCDESTROY => {
            CAPTION.set(None);
            HOVERED.set(HTNOWHERE);
            PRESSED.set(HTNOWHERE);
        }
        _ => {}
    }
    None
}

pub(super) fn paint(ctx: &egui::Context, bar: Rect, broker: Rect, actions_left: f32) {
    CAPTION.set(Some(Caption {
        pixels_per_point: ctx.pixels_per_point(),
        height: bar.height(),
        broker: broker.x_range(),
        actions_width: bar.right() - actions_left,
    }));

    // Keep the window controls visible when an in-app modal dims the charts.
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("caption"),
    ));
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    for (i, code) in [HTCLOSE, HTMAXBUTTON, HTMINBUTTON].into_iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(bar.right() - (i + 1) as f32 * BUTTON_WIDTH, bar.top()),
            vec2(BUTTON_WIDTH, bar.height()),
        );
        let hovered = HOVERED.get() == code;
        let bg = match (hovered, code) {
            (true, HTCLOSE) => Color32::from_rgb(196, 43, 28),
            (true, _) => style::HOVER,
            _ => style::SURFACE,
        };
        painter.rect_filled(rect, 0.0, bg);
        let stroke = Stroke::new(1.0, if hovered { Color32::WHITE } else { style::TEXT });
        let p = |x, y| rect.center() + vec2(x, y);
        match code {
            HTCLOSE => {
                painter.line_segment([p(-5.0, -5.0), p(5.0, 5.0)], stroke);
                painter.line_segment([p(-5.0, 5.0), p(5.0, -5.0)], stroke);
            }
            HTMAXBUTTON => {
                let mut square = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
                if maximized {
                    square.min += vec2(2.0, 0.0);
                    square.max -= vec2(0.0, 2.0);
                    painter.rect_stroke(square, 1.0, stroke, StrokeKind::Inside);
                    square = square.translate(vec2(-2.0, 2.0));
                }
                painter.rect(square, 1.0, bg, stroke, StrokeKind::Inside);
            }
            _ => {
                painter.line_segment([p(-5.0, 0.0), p(5.0, 0.0)], stroke);
            }
        }
    }
}

#[cfg(test)]
mod tests;
