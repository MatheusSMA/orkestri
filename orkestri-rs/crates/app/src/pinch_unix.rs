//! Own (BUGS #637): a trackpad's pinch on Linux. winit 0.30 hands none over there, but the X server (XInput 2.4: X.Org
//! 21.1, XWayland 21.1) tells whoever asks for a window's: asked on a connection and a thread of our own.
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{Mutex, Once};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt, Device, EventMask, XIEventMask};

static FACTOR: Mutex<f64> = Mutex::new(1.0);

/// How much was pinched since it was last asked: 1 nothing, more to zoom in.
pub fn take() -> f64 { std::mem::replace(&mut *FACTOR.lock().unwrap(), 1.0) }

pub fn listen(ctx: &egui::Context, frame: &eframe::Frame) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let window = match frame.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xlib(w)) => w.window as u32,
            Ok(RawWindowHandle::Xcb(w)) => w.window.get(),
            _ => return,
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || if let Err(e) = follow(&ctx, window) { eprintln!("trackpad pinch: {e}"); });
    });
}

fn follow(ctx: &egui::Context, window: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (x, _) = x11rb::connect(None)?;
    let has = x.xinput_xi_query_version(2, 4)?.reply()?;
    if (has.major_version, has.minor_version) < (2, 4) { return Err(format!("this X server has XInput {}.{}, not 2.4", has.major_version, has.minor_version).into()); }
    // Pinch begin, update and end (events 27 to 29).
    let mask = vec![XIEventMask::from(0b111u32 << 27)];
    x.xinput_xi_select_events(window, &[EventMask { deviceid: u16::from(Device::ALL_MASTER), mask }])?.check()?;
    let mut last = 1.0;
    loop {
        match x.wait_for_event()? {
            Event::XinputGesturePinchBegin(_) => last = 1.0,
            // Its scale is since the pinch began.
            Event::XinputGesturePinchUpdate(e) if e.scale > 0 => {
                let scale = e.scale as f64 / 65536.0;
                *FACTOR.lock().unwrap() *= scale / last;
                last = scale;
                ctx.request_repaint();
            }
            _ => {}
        }
    }
}
