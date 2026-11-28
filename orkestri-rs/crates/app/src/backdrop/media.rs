// Own (owner request 2026-11-20, BUGS #118): a backdrop file on a thread of its own, so the window never waits for
// a decoder. A still picture is decoded once (fitted to STILL_CAP, blurred if asked) and the thread ends; a GIF or an
// animated WebP (the image crate) and a video (Windows Media Foundation, the system's own decoders, no audio stream
// read) are played: one frame at a time, at most `fps` of them a second fitted to `cap` (the quality's), into one slot the
// window uploads to one texture, each new frame asking the window for a repaint (a 12 fps GIF repaints 12 times a
// second). The thread waits while the window has not asked for a frame lately (hidden, paused, off screen) and ends,
// dropping its decoder, when its Player is dropped.
use eframe::egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureId, TextureOptions, Vec2, pos2};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The longest side of a still picture's texture, in pixels.
pub const STILL_CAP: usize = 1920;
/// A player not asked for a frame for this long waits.
const IDLE: Duration = Duration::from_millis(300);

/// How a backdrop picture is laid in its area.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// Fills it, cut at two sides.
    Cover,
    /// Whole inside it, bars at two sides.
    Contain,
    /// Fills it, out of proportion.
    Stretch,
}

/// Where a picture of `size` goes in `area` for `fit`: the rectangle it is drawn in and the part of it shown (uv).
pub fn place(fit: Fit, size: Vec2, area: Rect) -> (Rect, Rect) {
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if size.x <= 0.0 || size.y <= 0.0 || fit == Fit::Stretch {
        return (area, full);
    }
    let (sx, sy) = (area.width() / size.x, area.height() / size.y);
    if fit == Fit::Contain {
        return (Rect::from_center_size(area.center(), size * sx.min(sy)), full);
    }
    // Cover: the middle part of the picture with the area's proportions.
    let shown = Vec2::new(area.width() / (size.x * sx.max(sy)), area.height() / (size.y * sx.max(sy)));
    (area, Rect::from_center_size(pos2(0.5, 0.5), shown))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Still,
    Animation,
    Video,
}

fn kind_of(path: &Path) -> Kind {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("gif" | "webp") => Kind::Animation,
        Some("mp4" | "m4v" | "mov" | "wmv" | "avi" | "mkv" | "webm") => Kind::Video,
        _ => Kind::Still,
    }
}

/// `w` by `h` fitted inside `cap` by `cap` (never made larger).
pub fn capped(w: usize, h: usize, cap: usize) -> (usize, usize) {
    let k = (cap as f64 / w.max(h).max(1) as f64).min(1.0);
    (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1))
}

/// A frame of `w` by `h` pixels, read by `pixel(x, y)` as [r, g, b, a], fitted inside `cap` (nearest pixel).
fn fitted(w: usize, h: usize, cap: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> ColorImage {
    let (dw, dh) = capped(w, h, cap);
    let mut pixels = Vec::with_capacity(dw * dh);
    for y in 0..dh {
        let sy = y * h / dh;
        for x in 0..dw {
            let [r, g, b, a] = pixel(x * w / dw, sy);
            pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a));
        }
    }
    ColorImage::new([dw, dh], pixels)
}

struct Shared {
    frame: Mutex<Option<ColorImage>>,
    asked: Mutex<Instant>,
    stop: AtomicBool,
    /// The thread has ended: what it had to show is in `frame` (or it failed).
    done: AtomicBool,
    failed: Mutex<Option<String>>,
    /// The window to repaint when a frame comes (none in tests).
    ctx: Option<Context>,
}

/// A backdrop file being shown: its thread and its texture. Dropped, its thread ends and the texture goes.
pub struct Player {
    shared: Arc<Shared>,
    texture: Option<TextureHandle>,
}

impl Player {
    /// Shows `path`: a still picture blurred by `blur`, a moving one at most `fps` frames a second of at most `cap` px.
    pub fn start(path: PathBuf, blur: f32, ctx: Option<Context>, cap: usize, fps: f64) -> Player {
        let kind = kind_of(&path);
        let shared = Arc::new(Shared { frame: Mutex::new(None), asked: Mutex::new(Instant::now()), stop: AtomicBool::new(false), done: AtomicBool::new(false), failed: Mutex::new(None), ctx });
        let s = shared.clone();
        std::thread::Builder::new().name("ork-backdrop".into()).spawn(move || {
            let result = match kind {
                Kind::Still => still(&path, blur).map(|image| put(&s, image)),
                Kind::Animation => play(&s, || animation(&path), cap, fps).or_else(|_| still(&path, blur).map(|image| put(&s, image))),
                Kind::Video => video::run(&s, &path, cap, fps),
            };
            if let Err(e) = result {
                *s.failed.lock().unwrap() = Some(e);
            }
            s.done.store(true, Ordering::Release);
            repaint(&s);
        }).expect("backdrop thread");
        Player { shared, texture: None }
    }

    /// The texture and its size, a new frame taken first; `playing` asks the thread for the next ones (the first one is
    /// always asked for, so a paused backdrop still shows).
    pub fn texture(&mut self, ctx: &Context, playing: bool) -> Option<(TextureId, Vec2)> {
        if playing || self.texture.is_none() {
            *self.shared.asked.lock().unwrap() = Instant::now();
        }
        if let Some(image) = self.shared.frame.lock().unwrap().take() {
            // "backdrop": theme.rs leaves these textures out of its colour management (a video's frames would cost it).
            match &mut self.texture {
                Some(t) => t.set(image, TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("backdrop", image, TextureOptions::LINEAR)),
            }
        }
        self.texture.as_ref().map(|t| (t.id(), t.size_vec2()))
    }

    pub fn failed(&self) -> Option<String> {
        self.shared.failed.lock().unwrap().clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

fn put(s: &Shared, image: ColorImage) {
    *s.frame.lock().unwrap() = Some(image);
    repaint(s);
}

/// One repaint of the window (egui answers a request without delay with two, measured: 28 a second for a 15 fps video).
fn repaint(s: &Shared) {
    if let Some(ctx) = &s.ctx {
        ctx.request_repaint_after(Duration::from_millis(1));
    }
}

/// A still picture, fitted inside STILL_CAP, blurred by `blur` px.
fn still(path: &Path, blur: f32) -> Result<ColorImage, String> {
    let mut image = image::open(path).map_err(|e| e.to_string())?;
    if image.width().max(image.height()) as usize > STILL_CAP {
        image = image.thumbnail(STILL_CAP as u32, STILL_CAP as u32);
    }
    if blur > 0.0 {
        image = image.fast_blur(blur);
    }
    let rgba = image.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// What a moving file gives: the next frame (its duration in seconds, None at the end), then the frame as an image.
trait Frames {
    fn advance(&mut self) -> Option<f64>;
    fn image(&self, cap: usize) -> Option<ColorImage>;
}

struct Animation {
    frames: image::Frames<'static>,
    current: Option<image::RgbaImage>,
}

impl Frames for Animation {
    fn advance(&mut self) -> Option<f64> {
        let frame = self.frames.next()?.ok()?;
        let (n, d) = frame.delay().numer_denom_ms();
        self.current = Some(frame.into_buffer());
        // A GIF that says 0 (or 10 ms) per frame is shown at 10 a second, as browsers do.
        Some(if d == 0 || (n as f64 / d as f64) < 20.0 { 0.1 } else { n as f64 / d as f64 / 1000.0 })
    }
    fn image(&self, cap: usize) -> Option<ColorImage> {
        let b = self.current.as_ref()?;
        let (w, h) = (b.width() as usize, b.height() as usize);
        Some(fitted(w, h, cap, |x, y| b.get_pixel(x as u32, y as u32).0))
    }
}

fn animation(path: &Path) -> Result<Box<dyn Frames>, String> {
    use image::AnimationDecoder;
    let file = std::io::BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?);
    let frames = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        image::codecs::gif::GifDecoder::new(file).map_err(|e| e.to_string())?.into_frames()
    } else {
        let d = image::codecs::webp::WebPDecoder::new(file).map_err(|e| e.to_string())?;
        if !d.has_animation() {
            return Err("still".into());
        }
        d.into_frames()
    };
    Ok(Box::new(Animation { frames, current: None }))
}

/// Plays what `open` gives, from the start again at its end, while the window asks for frames: at most `fps` frames
/// a second (a slower file at its own rate), fitted inside `cap`. A file of one frame is shown and the thread ends;
/// one of none is an error.
fn play(s: &Shared, open: impl Fn() -> Result<Box<dyn Frames>, String>, cap: usize, fps: f64) -> Result<(), String> {
    let mut source = open()?;
    let (mut wall, mut shown, mut count) = (0.0f64, 0.0f64, 0usize);
    let mut last = Instant::now();
    let step = 1.0 / fps;
    while !s.stop.load(Ordering::Acquire) {
        if s.asked.lock().unwrap().elapsed() > IDLE {
            last = Instant::now();
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let now = Instant::now();
        wall += now.duration_since(last).as_secs_f64();
        last = now;
        // Behind by more than half a second (a slow decoder): skip ahead instead of catching up.
        if wall - shown > 0.5 {
            shown = wall;
        }
        let mut fresh = false;
        while shown <= wall {
            match source.advance() {
                Some(d) => {
                    shown += d.max(0.001);
                    count += 1;
                    fresh = true;
                }
                None if count == 0 => return Err("no frames".into()),
                None if count == 1 => {
                    if let Some(image) = source.image(cap) {
                        put(s, image);
                    }
                    return Ok(());
                }
                None => {
                    source = open()?;
                    count = usize::MAX / 2; // a later pass: never taken for a one-frame file
                }
            }
        }
        if fresh && let Some(image) = source.image(cap) {
            put(s, image);
        }
        std::thread::sleep(Duration::from_secs_f64((shown - wall).clamp(step, 0.25)));
    }
    Ok(())
}

/// One pixel of BT.709 video-range YUV as [r, g, b, 255] (fixed point, 8 bits of fraction).
pub fn yuv(y: u8, u: u8, v: u8) -> [u8; 4] {
    let (c, u, v) = ((y as i32 - 16).max(0) * 298, u as i32 - 128, v as i32 - 128);
    let px = |n: i32| ((n + 128) >> 8).clamp(0, 255) as u8;
    [px(c + 459 * v), px(c - 55 * u - 136 * v), px(c + 541 * u), 255]
}

/// Videos through Media Foundation's source reader: the first video stream only (no audio is read), decoded by the
/// system's decoder into NV12 in low-latency mode, turned to RGB here only for the frames shown, at their capped size.
/// Measured on a 720p H.264 loop (release build, the window's own repaints included): this way +20 to +30 MB, 14 % of
/// a core in Econômico (the lean decoder below), 23 % in Normal; the reader's RGB32 conversion of every frame +81 MB
/// and 43 %; a Direct3D (DXVA) decoder 16 % but +150 MB; without low latency +50 to +70 MB. A decoder that gives no
/// NV12 falls back to the reader's RGB32.
// Own (owner request 2026-11-27, BUGS #353): Linux: videos through the system's ffmpeg: the first video stream only,
// scaled to the capped size and slowed to `fps` by ffmpeg itself, raw RGBA frames read from its output, played by the
// same `play` as the animations (ffprobe gives the size first). Missing ffmpeg: the backdrop says so.
#[cfg(unix)]
mod video {
    use super::{Frames, Shared, capped, play};
    use eframe::egui::ColorImage;
    use std::io::Read;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};

    struct Video {
        child: Child,
        size: (usize, usize),
        frame: Vec<u8>,
        step: f64,
    }

    impl Frames for Video {
        fn advance(&mut self) -> Option<f64> {
            self.child.stdout.as_mut()?.read_exact(&mut self.frame).ok()?;
            Some(self.step)
        }
        fn image(&self, _cap: usize) -> Option<ColorImage> {
            Some(ColorImage::from_rgba_unmultiplied([self.size.0, self.size.1], &self.frame))
        }
    }

    impl Drop for Video {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn size_of(path: &Path) -> Result<(usize, usize), String> {
        let out = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x"]).arg(path)
            .stdin(Stdio::null()).output().map_err(|_| "ffmpeg is not installed (sudo apt install ffmpeg)".to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        let (w, h) = text.trim().split_once('x').ok_or("not a video")?;
        Ok((w.trim().parse().map_err(|_| "not a video")?, h.trim().parse().map_err(|_| "not a video")?))
    }

    pub(super) fn run(s: &Shared, path: &Path, cap: usize, fps: f64) -> Result<(), String> {
        let (w, h) = size_of(path)?;
        let (w, h) = capped(w, h, cap);
        let (w, h) = (w.max(2) & !1, h.max(2) & !1);
        let open = || -> Result<Box<dyn Frames>, String> {
            let child = Command::new("ffmpeg").args(["-v", "error", "-nostdin", "-i"]).arg(path)
                .args(["-an", "-vf", &format!("fps={fps},scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
                .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "ffmpeg is not installed (sudo apt install ffmpeg)".to_string())?;
            Ok(Box::new(Video { child, size: (w, h), frame: vec![0; w * h * 4], step: 1.0 / fps }))
        };
        play(s, open, cap, fps)
    }
}

#[cfg(windows)]
mod video {
    use super::{Frames, Shared, fitted, play, yuv};
    use eframe::egui::ColorImage;
    use std::path::Path;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::core::{GUID, HSTRING, Interface};

    const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    struct Video {
        reader: IMFSourceReader,
        nv12: bool,
        /// The frame as decoded (the rows of its planes), and the part of it that is picture.
        size: (usize, usize),
        shown: (usize, usize),
        sample: Option<IMFSample>,
        /// The time of the last frame read (100 ns): frames are paced by their times, as a decoder may drop some.
        at: Option<i64>,
    }

    pub(super) fn run(s: &Shared, path: &Path, cap: usize, fps: f64) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let started = MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|e| e.message());
            // Shown at 15 a second or fewer, the decoder may drop the frames no other frame needs (half of a usual H.264).
            let lean = fps <= 15.0;
            let open = || open(path, MFVideoFormat_NV12, lean).or_else(|_| open(path, MFVideoFormat_RGB32, lean)).map(|v| Box::new(v) as Box<dyn Frames>).map_err(|e| e.message());
            let result = started.and_then(|_| play(s, open, cap, fps));
            let _ = MFShutdown();
            CoUninitialize();
            result
        }
    }

    /// The reader of `path` giving `format`: NV12 straight from the decoder, or RGB32 through the reader's converter;
    /// `lean`, its decoder told it may drop frames.
    unsafe fn open(path: &Path, format: GUID, lean: bool) -> windows::core::Result<Video> {
        unsafe {
            let nv12 = format == MFVideoFormat_NV12;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 2)?;
            let attributes = attributes.unwrap();
            // The decoder keeps fewer frames ahead (less memory; a backdrop has no sound to stay in step with).
            attributes.SetUINT32(&MF_LOW_LATENCY, 1)?;
            if !nv12 {
                attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            }
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attributes)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(STREAM, true)?;
            let wanted = MFCreateMediaType()?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &format)?;
            reader.SetCurrentMediaType(STREAM, None, &wanted)?;
            if lean {
                // The decoder on one thread (no workers spinning for a background), its fastest mode (the loop filter
                // left out: under the paper it does not show) and dropping the frames no other frame needs.
                let mut decoder = None;
                if let Ok(ex) = reader.cast::<IMFSourceReaderEx>() && ex.GetTransformForStream(STREAM, 0, None, &mut decoder).is_ok() && let Some(d) = decoder {
                    if let Ok(a) = d.GetAttributes() {
                        let _ = a.SetUINT32(&CODECAPI_AVDecNumWorkerThreads, 1);
                        let _ = a.SetUINT32(&CODECAPI_AVDecVideoFastDecodeMode, 32);
                    }
                    if let Ok(advise) = d.cast::<IMFQualityAdvise>() {
                        let _ = advise.SetDropMode(MF_DROP_MODE_1);
                    }
                }
            }
            let t = reader.GetCurrentMediaType(STREAM)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let size = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
            // A decoder pads the frame (1080 rows decoded as 1088): the aperture says what is picture (MFVideoArea: two
            // offsets, then the width and the height).
            let mut area = [0u8; 16];
            let shown = match t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
                Ok(()) => {
                    let n = |at: usize| i32::from_le_bytes(area[at..at + 4].try_into().unwrap()).max(1) as usize;
                    (n(8).min(size.0), n(12).min(size.1))
                }
                Err(_) => size,
            };
            Ok(Video { reader, nv12, size, shown, sample: None, at: None })
        }
    }

    impl Frames for Video {
        fn advance(&mut self) -> Option<f64> {
            unsafe {
                loop {
                    let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
                    self.reader.ReadSample(STREAM, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).ok()?;
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return None;
                    }
                    // A gap in the stream gives no sample: read on.
                    if let Some(sample) = sample {
                        // The time since the frame before (the frames dropped between them included), else its own.
                        let d = match self.at.replace(at) {
                            Some(before) if at > before => at - before,
                            _ => sample.GetSampleDuration().unwrap_or(0),
                        };
                        self.sample = Some(sample);
                        return Some(if d > 0 { (d as f64 / 1e7).min(1.0) } else { 1.0 / 30.0 });
                    }
                }
            }
        }

        fn image(&self, cap: usize) -> Option<ColorImage> {
            let ((w, h), (sw, sh)) = (self.size, self.shown);
            unsafe {
                let buffer = self.sample.as_ref()?.ConvertToContiguousBuffer().ok()?;
                // Where row 0 starts and how far apart rows are (a 2D buffer may say a negative pitch: bottom-up RGB).
                let b2 = buffer.cast::<IMF2DBuffer>().ok();
                let (mut p, mut pitch, mut len) = (std::ptr::null_mut::<u8>(), 0i32, 0u32);
                match &b2 {
                    Some(b) => b.Lock2D(&mut p, &mut pitch).ok()?,
                    None => {
                        buffer.Lock(&mut p, None, Some(&mut len)).ok()?;
                        pitch = (if self.nv12 { w } else { 4 * w }) as i32;
                    }
                }
                let whole = b2.is_some() || len as usize >= if self.nv12 { w * h * 3 / 2 } else { 4 * w * h };
                let row = |y: usize| p.offset(y as isize * pitch as isize);
                let image = whole.then(|| if self.nv12 {
                    // NV12: a byte of luma per pixel, then a (U, V) pair per 2 x 2 pixels. The luma may have more rows
                    // than the frame says (1080 decoded in 1088): the chroma starts after all of them (measured).
                    let total = buffer.GetCurrentLength().unwrap_or(len) as usize;
                    let uv = row((total * 2 / (3 * pitch.unsigned_abs().max(1) as usize)).max(h));
                    fitted(sw, sh, cap, |x, y| {
                        let q = uv.offset((y / 2) as isize * pitch as isize + (x & !1) as isize);
                        yuv(*row(y).add(x), *q, *q.add(1))
                    })
                } else {
                    // RGB32: B, G, R, X.
                    fitted(sw, sh, cap, |x, y| {
                        let px = row(y).add(4 * x);
                        [*px.add(2), *px.add(1), *px, 255]
                    })
                });
                let _ = match &b2 {
                    Some(b) => b.Unlock2D(),
                    None => buffer.Unlock(),
                };
                image
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), Vec2::new(w, h))
    }

    #[test]
    fn a_picture_covers_contains_or_stretches_over_its_area() {
        let area = rect(100.0, 50.0, 800.0, 400.0); // 2:1
        let wide = Vec2::new(1600.0, 400.0); // 4:1
        // Cover: the whole area, the middle half of the picture's width.
        let (dest, uv) = place(Fit::Cover, wide, area);
        assert_eq!(dest, area);
        assert_eq!(uv, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
        // A tall picture: the middle of its height.
        let (_, uv) = place(Fit::Cover, Vec2::new(400.0, 400.0), area);
        assert_eq!(uv, Rect::from_min_max(pos2(0.0, 0.25), pos2(1.0, 0.75)));
        // Contain: the whole picture, centred, bars above and below.
        let (dest, uv) = place(Fit::Contain, wide, area);
        assert_eq!((dest, uv.size()), (rect(100.0, 150.0, 800.0, 200.0), Vec2::splat(1.0)));
        let (dest, _) = place(Fit::Contain, Vec2::new(100.0, 100.0), area);
        assert_eq!(dest, rect(300.0, 50.0, 400.0, 400.0));
        assert_eq!(place(Fit::Stretch, wide, area), (area, rect(0.0, 0.0, 1.0, 1.0)));
        // A picture of no size (not read yet) fills the area.
        assert_eq!(place(Fit::Cover, Vec2::ZERO, area).0, area);
    }

    #[test]
    fn frames_are_capped_and_never_made_larger() {
        assert_eq!(capped(1920, 1080, 1280), (1280, 720));
        assert_eq!(capped(1080, 1920, 1280), (720, 1280));
        assert_eq!(capped(640, 360, 1280), (640, 360));
        let image = fitted(4, 2, 2, |x, y| [x as u8, y as u8, 0, 255]);
        assert_eq!(image.size, [2, 1]);
        assert_eq!(image.pixels, vec![Color32::from_rgb(0, 0, 0), Color32::from_rgb(2, 0, 0)]);
        assert_eq!((kind_of(Path::new("a.MP4")), kind_of(Path::new("b.gif")), kind_of(Path::new("c.jpg"))), (Kind::Video, Kind::Animation, Kind::Still));
        // BT.709 video range: black, white, and pure red as an encoder writes it.
        assert_eq!((yuv(16, 128, 128), yuv(235, 128, 128)), ([0, 0, 0, 255], [255, 255, 255, 255]));
        let [r, g, b, _] = yuv(63, 102, 240);
        assert!(r >= 253 && g <= 2 && b <= 2, "{r} {g} {b}");
    }

    /// A GIF of three frames written here, played: frames come while it is asked for, it waits when it is not, and it
    /// ends with its player.
    #[test]
    fn an_animation_plays_while_asked_and_stops_with_its_player() {
        use image::{Delay, Frame, RgbaImage, codecs::gif::GifEncoder};
        let dir = std::env::temp_dir().join(format!("ork-backdrop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("three.gif");
        {
            let mut gif = GifEncoder::new(std::fs::File::create(&path).unwrap());
            for c in [255u8, 128, 0] {
                let frame = Frame::from_parts(RgbaImage::from_pixel(8, 4, image::Rgba([c, 0, 0, 255])), 0, 0, Delay::from_numer_denom_ms(50, 1));
                gif.encode_frame(frame).unwrap();
            }
        }
        let p = Player::start(path.clone(), 0.0, None, 640, 15.0);
        let mut reds = std::collections::HashSet::new();
        let until = Instant::now() + Duration::from_secs(3);
        while reds.len() < 3 && Instant::now() < until {
            *p.shared.asked.lock().unwrap() = Instant::now();
            if let Some(f) = p.shared.frame.lock().unwrap().take() {
                assert_eq!(f.size, [8, 4]);
                reds.insert(f.pixels[0].r());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(reds.len(), 3, "every frame shown in turn: {reds:?}");
        assert!(!p.shared.done.load(Ordering::Acquire) && p.failed().is_none());
        // Not asked for (hidden or off screen): no frame comes.
        std::thread::sleep(IDLE + Duration::from_millis(150));
        p.shared.frame.lock().unwrap().take();
        std::thread::sleep(Duration::from_millis(300));
        assert!(p.shared.frame.lock().unwrap().is_none(), "a paused player made a frame");
        // Dropped: the thread ends.
        let shared = p.shared.clone();
        drop(p);
        let until = Instant::now() + Duration::from_secs(2);
        while !shared.done.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(shared.done.load(Ordering::Acquire), "the thread ended with its player");
        // A missing file fails without taking the window down.
        let gone = Player::start(dir.join("nothing.png"), 0.0, None, 640, 15.0);
        let until = Instant::now() + Duration::from_secs(2);
        while !gone.shared.done.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(gone.failed().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
