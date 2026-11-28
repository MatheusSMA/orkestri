// Own (owner report 2026-11-25, BUGS #277: "ainda trava bastante o emulador... no Android Studio esse pixel 9 consigo de
// boa"): the Android emulator's own gRPC endpoint, the one Android Studio's embedded emulator uses. The screen comes as a
// stream scaled down by the emulator (a frame only when it changes), and the touches go as mouse events the moment the
// pointer moves, instead of adb screencap (16 MB a frame on a Pixel 9 Pro XL, about one a second) and `input`.
// The endpoint and its token are in the emulator's discovery file (<temp>\avd\running\pid_<pid>.ini).
// ponytail: plain gRPC over h2 with a hand-written protobuf of the three messages used; the MMAP transport (no pixels
// over the socket) is the upgrade if 720 px frames are still heavy. Landscape: scaled by the longer side only.
use bytes::Bytes;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub type Frame = Arc<Mutex<Option<(usize, usize, Vec<u8>)>>>;
type Mouse = tokio::sync::mpsc::UnboundedSender<(i64, i64, u64)>;

/// The width the emulator scales its frames to: sharp in a card, a fraction of the full screen. (Asked with a height too:
/// with the width alone it sent the full screen.)
const WIDTH: u64 = 720;

static MICE: LazyLock<Mutex<HashMap<String, Mouse>>> = LazyLock::new(Default::default);

/// Whether `serial`'s screen comes by gRPC (its touches then go by `mouse`).
pub fn active(serial: &str) -> bool {
    MICE.lock().unwrap().contains_key(serial)
}

/// A mouse event at (x, y) in the pixels of the frame shown; buttons 1 pressed, 0 released.
pub fn mouse(serial: &str, x: i64, y: i64, buttons: u64) {
    if let Some(tx) = MICE.lock().unwrap().get(serial) {
        let _ = tx.send((x, y, buttons));
    }
}

struct Endpoint {
    port: u16,
    token: String,
    /// The longer side of the device's screen, in its own pixels.
    long: u64,
}

fn ini<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()))
}

fn endpoint(serial: &str, temps: &[PathBuf]) -> Option<Endpoint> {
    let console = serial.strip_prefix("emulator-")?;
    for dir in temps {
        let Ok(entries) = std::fs::read_dir(dir.join("avd").join("running")) else { continue };
        for e in entries.flatten() {
            if !e.file_name().to_string_lossy().starts_with("pid_") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
            if ini(&text, "port.serial") != Some(console) {
                continue;
            }
            let config = std::fs::read_to_string(PathBuf::from(ini(&text, "avd.dir")?).join("config.ini")).ok()?;
            let side = |k| ini(&config, k).and_then(|v| v.parse::<u64>().ok());
            return Some(Endpoint { port: ini(&text, "grpc.port")?.parse().ok()?, token: ini(&text, "grpc.token")?.to_owned(), long: side("hw.lcd.width")?.max(side("hw.lcd.height")?) });
        }
    }
    None
}

/// Streams `serial`'s screen into `frame` while `alive`. False when the emulator's gRPC can't be reached (the caller reads
/// the screen by adb instead).
pub fn stream(serial: &str, temps: &[PathBuf], frame: Frame, ctx: egui::Context, alive: &dyn Fn() -> bool) -> bool {
    let Some(ep) = endpoint(serial, temps) else { return false };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return false };
    let shown = Arc::new(AtomicUsize::new(0));
    let streamed = rt.block_on(async {
        let Ok(tcp) = tokio::net::TcpStream::connect(("127.0.0.1", ep.port)).await else { return false };
        let _ = tcp.set_nodelay(true);
        let Ok((client, conn)) = h2::client::Builder::new().initial_window_size(8 << 20).initial_connection_window_size(32 << 20).handshake::<_, Bytes>(tcp).await else { return false };
        tokio::spawn(async move {
            let _ = conn.await;
        });
        let Some(mut body) = call(client.clone(), &ep, "streamScreenshot", message(&[(1, 2), (3, WIDTH), (4, WIDTH * 3)])).await else { return false };
        // The touches: scaled from the frame's pixels to the device's, sent in order.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        MICE.lock().unwrap().insert(serial.to_owned(), tx);
        let (seen, long, port, token) = (shown.clone(), ep.long as i64, ep.port, ep.token.clone());
        tokio::spawn(async move {
            let ep = Endpoint { port, token, long: long as u64 };
            while let Some((x, y, buttons)) = rx.recv().await {
                let img = seen.load(Ordering::Relaxed).max(1) as i64;
                let at = |v: i64| (v.max(0) * long / img) as u64;
                if let Some(mut r) = call(client.clone(), &ep, "sendMouse", message(&[(1, at(x)), (2, at(y)), (3, buttons)])).await {
                    while r.data().await.is_some() {}
                }
            }
        });
        let mut flow = body.flow_control().clone();
        let mut buf: Vec<u8> = Vec::new();
        while alive() {
            match tokio::time::timeout(Duration::from_millis(500), body.data()).await {
                Err(_) => continue,
                Ok(Some(Ok(chunk))) => {
                    let _ = flow.release_capacity(chunk.len());
                    buf.extend_from_slice(&chunk);
                    // gRPC messages: a flag byte, a big-endian length, the protobuf.
                    while buf.len() >= 5 {
                        let n = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
                        if buf.len() < 5 + n {
                            break;
                        }
                        if let Some((w, h, rgb)) = image(&buf[5..5 + n]) {
                            shown.store(w.max(h), Ordering::Relaxed);
                            let rgba = rgb.chunks_exact(3).take(w * h).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                            *frame.lock().unwrap() = Some((w, h, rgba));
                            ctx.request_repaint();
                        }
                        buf.drain(..5 + n);
                    }
                }
                Ok(_) => break,
            }
        }
        true
    });
    MICE.lock().unwrap().remove(serial);
    streamed
}

/// A unary or server-streaming call of EmulatorController; the response's body, if the call was accepted.
async fn call(client: h2::client::SendRequest<Bytes>, ep: &Endpoint, method: &str, message: Vec<u8>) -> Option<h2::RecvStream> {
    let mut client = client.ready().await.ok()?;
    let request = http::Request::post(format!("http://127.0.0.1:{}/android.emulation.control.EmulatorController/{method}", ep.port))
        .header("content-type", "application/grpc")
        .header("te", "trailers")
        .header("authorization", format!("Bearer {}", ep.token))
        .body(())
        .ok()?;
    let (response, mut send) = client.send_request(request, false).ok()?;
    let mut framed = vec![0u8];
    framed.extend((message.len() as u32).to_be_bytes());
    framed.extend(message);
    send.send_data(framed.into(), true).ok()?;
    let response = response.await.ok()?;
    // A refused call answers 200 with its grpc-status in the headers (no body).
    let ok = response.status() == 200 && response.headers().get("grpc-status").is_none_or(|s| s == "0");
    ok.then(|| response.into_body())
}

/// A protobuf message of varint fields.
fn message(fields: &[(u64, u64)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(field, value) in fields {
        put(&mut out, field << 3);
        put(&mut out, value);
    }
    out
}

fn put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn varint(m: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let b = *m.first()?;
        *m = &m[1..];
        v |= u64::from(b & 0x7f) << (7 * i);
        if b < 0x80 {
            return Some(v);
        }
    }
    None
}

enum Field<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

fn fields<'a>(mut m: &'a [u8]) -> Option<Vec<(u64, Field<'a>)>> {
    let mut out = Vec::new();
    while !m.is_empty() {
        let key = varint(&mut m)?;
        let f = match key & 7 {
            0 => Field::Int(varint(&mut m)?),
            2 => {
                let n = varint(&mut m)? as usize;
                let b = m.get(..n)?;
                m = &m[n..];
                Field::Bytes(b)
            }
            1 => {
                m = m.get(8..)?;
                continue;
            }
            5 => {
                m = m.get(4..)?;
                continue;
            }
            _ => return None,
        };
        out.push((key >> 3, f));
    }
    Some(out)
}

/// An `Image`: its format's width (3) and height (4), and the RGB888 pixels (4). None for the empty frames of a dark
/// display.
fn image(m: &[u8]) -> Option<(usize, usize, &[u8])> {
    let (mut w, mut h, mut px) = (0, 0, None);
    for (field, value) in fields(m)? {
        match (field, value) {
            (1, Field::Bytes(format)) => {
                for (k, v) in fields(format)? {
                    match (k, v) {
                        (3, Field::Int(x)) => w = x as usize,
                        (4, Field::Int(x)) => h = x as usize,
                        _ => {}
                    }
                }
            }
            (4, Field::Bytes(b)) => px = Some(b),
            _ => {}
        }
    }
    let px = px?;
    (w > 0 && h > 0 && px.len() >= w * h * 3).then_some((w, h, px))
}

#[cfg(test)]
mod tests {
    // BUGS #277: an Image of 2x1 RGB888 (format { format 2, width 2, height 1 }, image) is read; an empty one is not.
    #[test]
    fn emulator_frames_are_read() {
        let format = super::message(&[(1, 2), (3, 2), (4, 1)]);
        let mut m = vec![0x0a, format.len() as u8];
        m.extend(&format);
        m.extend([0x22, 6, 1, 2, 3, 4, 5, 6, 0x28, 7]);
        assert_eq!(super::image(&m), Some((2, 1, &[1u8, 2, 3, 4, 5, 6][..])));
        assert_eq!(super::image(&[0x0a, 0]), None);
        assert_eq!(super::message(&[(3, 720)]), vec![0x18, 0xd0, 0x05]);
    }
}
