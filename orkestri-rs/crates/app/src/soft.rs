// Own (owner request 2026-11-19): drawing without the GPU. WARP rasterised egui's frame at about 30 Mpx/s (450 ms a
// frame at 3440x1440, measured 2026-11-19); here egui's meshes are rasterised on the CPU (egui_software_backend), only where
// the frame changed (the shapes that differ from the last frame's), split in bands drawn on as many threads, and the
// changed rows go to the window with GDI. eframe still runs the window on wgpu (WARP), which is handed an empty,
// transparent frame: the GDI picture under it is what shows.
// ponytail: WARP still clears and presents that empty frame (about 5 ms a frame and its device's memory); a window
// without a wgpu surface in this mode (eframe's runner replaced, or egui-wgpu patched) removes both.
use eframe::egui::{self, ClippedPrimitive, Rect, ViewportCommand, ViewportId, epaint::{ClippedShape, Primitive}, pos2, vec2};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The paper under the frame (`App::clear_color`), premultiplied BGRA.
pub static PAPER: AtomicU32 = AtomicU32::new(0);

pub struct Soft {
    /// One renderer a thread (each keeps its own copy of the textures).
    bands: Vec<EguiSoftwareRender>,
    /// The window's picture, kept between frames: a frame redraws only what changed.
    buffer: Vec<[u8; 4]>,
    /// What the buffer shows: the shapes, and the size, scale and paper they were drawn at.
    last: (Vec<ClippedShape>, [u32; 4]),
    /// Where the portal pages (child windows) stood: the window's pixels they uncover when they move were never drawn.
    pages: Vec<[i32; 9]>,
}

impl Soft {
    pub fn new() -> Self {
        // ponytail: a band per two hardware threads, at most 8; measured at 3440x1440 the frame drew in ~35 ms on one.
        let n = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8));
        // Without its cache: the cache redraws a whole mesh (egui merges a layer into one) and composites the whole
        // window for any change, measured slower than drawing the bands afresh (pan 39 ms against 8 ms) and twice the memory.
        Soft { bands: (0..n).map(|_| EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false)).collect(), buffer: vec![], last: Default::default(), pages: vec![] }
    }

    /// Hands the textures that came to every band, drawing nothing.
    fn textures(&mut self, delta: &egui::TexturesDelta, ppp: f32) {
        for band in &mut self.bands {
            band.render(&mut BufferMutRef::new(&mut [[0; 4]], 1, 1), &[], delta, ppp);
        }
    }
}

/// Where a shape can put ink (its antialiased edge included).
fn ink(s: &ClippedShape) -> Rect {
    s.transform_after_tessellation.mul_rect(s.shape.visual_bounding_rect()).expand(1.0).intersect(s.clip_rect)
}

/// The part of the window to draw again: the shapes that are not the last frame's, where they are and where they were.
/// Everything when the size, scale or paper changed, a texture changed (a picture's pixels, not its shapes), or shapes
/// came or went (z-order shifts every later one).
fn damage(last: &(Vec<ClippedShape>, [u32; 4]), shapes: &[ClippedShape], key: [u32; 4], textures: bool, screen: Rect) -> Rect {
    if last.1 != key || textures || last.0.len() != shapes.len() {
        return screen;
    }
    let changed = shapes.iter().zip(&last.0).filter(|(a, b)| a != b);
    changed.fold(Rect::NOTHING, |d, (a, b)| d.union(ink(a)).union(ink(b))).intersect(screen)
}

impl egui::Plugin for Soft {
    fn debug_name(&self) -> &'static str {
        "soft"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let hwnd = crate::bridge::WINDOW.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        let mut client = unsafe { std::mem::zeroed() };
        if !hwnd.is_null() {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client) };
        }
        let (w, h) = (client.right.max(0) as usize, client.bottom.max(0) as usize);
        let ppp = output.pixels_per_point;
        if w == 0 || h == 0 {
            // Minimised (or before the window): nothing to draw, but every band keeps the textures that came.
            self.textures(&output.textures_delta, ppp);
            self.last = Default::default();
            return;
        }
        // Paint callbacks (the portal pages' `present`) stay with wgpu, which runs them; the rest is drawn here.
        let (callbacks, shapes): (Vec<_>, Vec<_>) = std::mem::take(&mut output.shapes).into_iter().partition(|s| matches!(s.shape, egui::Shape::Callback(_)));
        output.shapes = callbacks;
        let paper = PAPER.load(Ordering::Relaxed);
        let key = [w as u32, h as u32, ppp.to_bits(), paper];
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(w as f32, h as f32) / ppp);
        let pages = pages(hwnd);
        let moved = std::mem::replace(&mut self.pages, pages) != self.pages;
        let d = if moved { screen } else { damage(&self.last, &shapes, key, !output.textures_delta.set.is_empty(), screen) };
        // Whole pixels, so that the paper laid and the shapes clipped cover the same ones.
        let (x0, y0) = ((d.min.x * ppp).floor().max(0.0) as usize, (d.min.y * ppp).floor().max(0.0) as usize);
        let (x1, y1) = (((d.max.x * ppp).ceil().max(0.0) as usize).min(w), ((d.max.y * ppp).ceil().max(0.0) as usize).min(h));
        if x1 > x0 && y1 > y0 {
            let d = Rect::from_min_max(pos2(x0 as f32, y0 as f32) / ppp, pos2(x1 as f32, y1 as f32) / ppp);
            let inside: Vec<ClippedShape> = shapes.iter().filter(|s| ink(s).intersects(d)).map(|s| ClippedShape { clip_rect: s.clip_rect.intersect(d), ..s.clone() }).collect();
            let prims = ctx.tessellate(inside, ppp);
            self.buffer.resize(w * h, [0; 4]);
            // Four bands a thread, taken in turn: a band of text costs more than one of plain paper.
            let rows = (y1 - y0).div_ceil(self.bands.len() * 4);
            let queue = std::sync::Mutex::new(self.buffer[y0 * w..y1 * w].chunks_mut(rows * w).enumerate());
            let (prims, queue, paper, none) = (&prims, &queue, paper.to_le_bytes(), &egui::TexturesDelta::default());
            let delta = &output.textures_delta;
            std::thread::scope(|s| {
                for renderer in &mut self.bands {
                    s.spawn(move || {
                        // The textures that came go to each renderer once, whether it draws a band or not.
                        let mut textures = Some(delta);
                        while let Some((i, pixels)) = {  queue.lock().unwrap().next() } {
                            pixels.chunks_mut(w).for_each(|row| row[x0..x1].fill(paper));
                            // The band's own frame: what crosses it, moved up by the rows above it.
                            let (top, height) = ((y0 + i * rows) as f32 / ppp, pixels.len() / w);
                            let area = Rect::from_min_size(pos2(0.0, top), vec2(w as f32, height as f32) / ppp);
                            let up = vec2(0.0, -top);
                            let mine: Vec<ClippedPrimitive> = prims.iter().filter(|p| p.clip_rect.intersects(area)).filter_map(|p| match &p.primitive {
                                Primitive::Mesh(mesh) => Some(ClippedPrimitive { clip_rect: p.clip_rect.translate(up), primitive: Primitive::Mesh(slice(mesh, area)) }),
                                Primitive::Callback(_) => None,
                            }).collect();
                            renderer.render(&mut BufferMutRef::new(pixels, w, height), &mine, textures.take().unwrap_or(none), ppp);
                        }
                        if let Some(delta) = textures {
                            renderer.render(&mut BufferMutRef::new(&mut [[0; 4]], 1, 1), &[], delta, ppp);
                        }
                    });
                }
            });
            present(hwnd, &self.buffer[y0 * w..y1 * w], w, y0, y1 - y0);
        } else if !output.textures_delta.set.is_empty() {
            self.textures(&output.textures_delta, ppp);
        }
        self.last = (shapes, key);
        // A screenshot (ork-inspect, the portal captures) is this picture: wgpu's frame is empty.
        if let Some(root) = output.viewport_output.get_mut(&ViewportId::ROOT) {
            for command in std::mem::take(&mut root.commands) {
                match command {
                    ViewportCommand::Screenshot(callback) => {
                        let rgba: Vec<u8> = self.buffer.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
                        callback.complete(Arc::new(egui::ColorImage::from_rgba_premultiplied([w, h], &rgba)));
                        ctx.request_repaint();
                    }
                    other => root.commands.push(other),
                }
            }
        }
    }
}

/// The triangles of `mesh` that cross the band `area`, moved up to the band's top: a band draws only its own (the
/// canvas is one mesh of every card, which each band would otherwise set up whole).
fn slice(mesh: &egui::Mesh, area: Rect) -> egui::Mesh {
    let mut out = egui::Mesh::with_texture(mesh.texture_id);
    let mut moved = vec![u32::MAX; mesh.vertices.len()];
    for t in mesh.indices.as_chunks::<3>().0 {
        let ys = t.map(|i| mesh.vertices[i as usize].pos.y);
        if ys.iter().all(|&y| y < area.min.y) || ys.iter().all(|&y| y > area.max.y) {
            continue;
        }
        for &i in t {
            if moved[i as usize] == u32::MAX {
                moved[i as usize] = out.vertices.len() as u32;
                let mut v = mesh.vertices[i as usize];
                v.pos.y -= area.min.y;
                out.vertices.push(v);
            }
            out.indices.push(moved[i as usize]);
        }
    }
    out
}

/// The child windows (portal pages): place, visible part and whether shown. The window's picture is drawn around
/// them (they are clipped out), so where one was stays undrawn until the next frame draws everything again.
fn pages(hwnd: windows_sys::Win32::Foundation::HWND) -> Vec<[i32; 9]> {
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::GetWindowRgnBox, UI::WindowsAndMessaging::*};
    let mut out = vec![];
    let mut child = unsafe { GetWindow(hwnd, GW_CHILD) };
    while !child.is_null() {
        let (mut r, mut region) = (RECT::default(), RECT::default());
        unsafe {
            GetWindowRect(child, &mut r);
            GetWindowRgnBox(child, &mut region);
        }
        out.push([r.left, r.top, r.right, r.bottom, region.left, region.top, region.right, region.bottom, unsafe { IsWindowVisible(child) }]);
        child = unsafe { GetWindow(child, GW_HWNDNEXT) };
    }
    out
}

/// Rows `top..top + height` of the window, from `rows` (whole rows of the window's width).
fn present(hwnd: windows_sys::Win32::Foundation::HWND, rows: &[[u8; 4]], w: usize, top: usize, height: usize) {
    use windows_sys::Win32::Graphics::Gdi::*;
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w as i32;
    info.bmiHeader.biHeight = -(height as i32); // top-down rows
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    unsafe {
        // The portal pages are child windows: they are left out.
        let dc = GetDCEx(hwnd, std::ptr::null_mut(), DCX_CACHE | DCX_CLIPCHILDREN);
        SetDIBitsToDevice(dc, 0, top as i32, w as u32, height as u32, 0, 0, 0, height as u32, rows.as_ptr().cast(), &info, DIB_RGB_COLORS);
        ReleaseDC(hwnd, dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, Shape};

    #[test]
    fn redraws_only_where_a_shape_changed() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        let card = |x: f32| ClippedShape::new(screen, Shape::rect_filled(Rect::from_min_size(pos2(x, 100.0), vec2(50.0, 40.0)), 0.0, Color32::RED));
        let back = ClippedShape::new(screen, Shape::rect_filled(screen, 0.0, Color32::WHITE));
        let last = (vec![back.clone(), card(10.0)], [1, 2, 3, 4]);
        // Nothing changed: nothing to draw.
        assert!(!damage(&last, &[back.clone(), card(10.0)], [1, 2, 3, 4], false, screen).is_positive());
        // A card moved: where it was and where it is (edges included), not the background.
        let d = damage(&last, &[back.clone(), card(200.0)], [1, 2, 3, 4], false, screen);
        assert_eq!(d, Rect::from_min_max(pos2(9.0, 99.0), pos2(251.0, 141.0)));
        // A shape more, a texture, or another size or paper: everything.
        assert_eq!(damage(&last, &[back.clone(), card(10.0), card(300.0)], [1, 2, 3, 4], false, screen), screen);
        assert_eq!(damage(&last, &[back.clone(), card(10.0)], [1, 2, 3, 4], true, screen), screen);
        assert_eq!(damage(&last, &[back, card(10.0)], [1, 2, 3, 5], false, screen), screen);
    }
}
