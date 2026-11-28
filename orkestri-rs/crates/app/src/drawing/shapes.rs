// ui/src/drawing/shapes.js: outlines of the rectangle tool's shapes and of the fills, in canvas units. Pure. As observed
// on the current app (run vela-shapes 1794940672034: one 160 x 100 drag per shape, corners of radius 6; run vela-td3 for
// 160 x 50). SPEC_DEVIATION: every shape was observed at one size; the vertex fractions are scaled with the box, and the
// arrow heads and parallelogram slant are 0.38 x the shorter side (both readings fit the one sample).
use super::model::{Path, P};
use crate::canvas::Frame;

/// The shape menu ("Formas"), in its order: stored `tool`, label, and the inner svg of its lucide glyph on a 24 grid.
pub const SHAPES: [(&str, &str, &str); 16] = [
    ("rectangle", "Retângulo", r#"<rect x="3" y="3" width="18" height="18" rx="2"/>"#),
    ("ellipse", "Elipse", r#"<circle cx="12" cy="12" r="10"/>"#),
    ("triangle", "Triângulo", r#"<path d="M13.73 4a2 2 0 0 0-3.46 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/>"#),
    ("diamond", "Losango", r#"<path d="M2.7 10.3a2.41 2.41 0 0 0 0 3.41l7.59 7.59a2.41 2.41 0 0 0 3.41 0l7.59-7.59a2.41 2.41 0 0 0 0-3.41l-7.59-7.59a2.41 2.41 0 0 0-3.41 0Z"/>"#),
    ("hexagon", "Hexágono", r#"<path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/>"#),
    ("oval", "Oval", r#"<path d="m10.5 20.5 10-10a4.95 4.95 0 1 0-7-7l-10 10a4.95 4.95 0 1 0 7 7Z"/><path d="m8.5 8.5 7 7"/>"#),
    ("parallelogram", "Paralelogramo", r#"<path d="M2.7 10.3a2.41 2.41 0 0 0 0 3.41l7.59 7.59a2.41 2.41 0 0 0 3.41 0l7.59-7.59a2.41 2.41 0 0 0 0-3.41l-7.59-7.59a2.41 2.41 0 0 0-3.41 0Z"/>"#),
    ("star", "Estrela", r#"<path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"/>"#),
    ("cloud", "Nuvem", r#"<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>"#),
    ("heart", "Coração", r#"<path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/>"#),
    ("xBox", "Caixa X", r#"<rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>"#),
    ("checkBox", "Caixa de seleção", r#"<path d="M21 10.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h12.5"/><path d="m9 11 3 3L22 4"/>"#),
    ("blockArrowLeft", "Seta para a Esquerda", r#"<path d="M18 15h-6v4l-7-7 7-7v4h6v6z"/>"#),
    ("blockArrowUp", "Seta para Cima", r#"<path d="M9 18v-6H5l7-7 7 7h-4v6H9z"/>"#),
    ("blockArrowDown", "Seta para Baixo", r#"<path d="M15 6v6h4l-7 7-7-7h4V6h6z"/>"#),
    ("blockArrowRight", "Seta para a Direita", r#"<path d="M6 9h6V5l7 7-7 7v-4H6V9z"/>"#),
];

pub fn is_shape(tool: &str) -> bool {
    SHAPES.iter().any(|s| s.0 == tool)
}

const CLOUD: [P; 110] = [[0.338,0.161],[0.349,0.127],[0.364,0.095],[0.381,0.068],[0.4,0.044],[0.421,0.025],[0.444,0.01],[0.467,0.001],[0.492,-0.003],[0.516,-0.001],[0.54,0.005],[0.563,0.018],[0.585,0.035],[0.605,0.056],[0.623,0.082],[0.639,0.112],[0.652,0.145],[0.666,0.149],[0.685,0.124],[0.706,0.105],[0.729,0.092],[0.753,0.084],[0.778,0.083],[0.802,0.087],[0.826,0.098],[0.848,0.115],[0.868,0.137],[0.886,0.164],[0.901,0.195],[0.913,0.229],[0.921,0.266],[0.926,0.305],[0.926,0.344],[0.933,0.378],[0.946,0.411],[0.956,0.447],[0.963,0.485],[0.966,0.523],[0.965,0.563],[0.961,0.601],[0.953,0.638],[0.942,0.673],[0.928,0.705],[0.911,0.733],[0.891,0.756],[0.87,0.775],[0.847,0.789],[0.829,0.81],[0.817,0.843],[0.801,0.873],[0.783,0.898],[0.763,0.92],[0.742,0.936],[0.719,0.948],[0.695,0.954],[0.671,0.955],[0.647,0.951],[0.624,0.941],[0.602,0.926],[0.581,0.906],[0.562,0.881],[0.545,0.909],[0.527,0.933],[0.506,0.954],[0.484,0.97],[0.461,0.982],[0.437,0.989],[0.413,0.992],[0.388,0.99],[0.364,0.983],[0.341,0.971],[0.319,0.956],[0.298,0.936],[0.279,0.912],[0.262,0.884],[0.242,0.875],[0.218,0.882],[0.194,0.882],[0.17,0.877],[0.146,0.866],[0.124,0.849],[0.104,0.827],[0.086,0.801],[0.071,0.77],[0.059,0.736],[0.05,0.699],[0.045,0.661],[0.044,0.622],[0.047,0.583],[0.053,0.545],[0.062,0.51],[0.075,0.476],[0.091,0.447],[0.095,0.416],[0.087,0.378],[0.084,0.339],[0.084,0.299],[0.089,0.26],[0.098,0.223],[0.11,0.189],[0.126,0.159],[0.145,0.133],[0.166,0.113],[0.189,0.098],[0.214,0.09],[0.238,0.089],[0.263,0.094],[0.287,0.106],[0.309,0.124],[0.329,0.147]];
const STAR: [P; 10] = [[0.5, 0.0], [0.6541, 0.3262], [0.9988, 0.3785], [0.7494, 0.6324], [0.8083, 0.9909], [0.5, 0.8216], [0.1917, 0.9909], [0.2506, 0.6324], [0.0012, 0.3785], [0.3459, 0.3262]];

/// A polygon with rounded corners, as the current app draws it: from each vertex the outline is cut back along both
/// edges by r x min(1, angle / 90 degrees) (observed: 6 at right angles, 3.42 at 51.3, 5.15 at 77.3, 6 at 116 and 145),
/// never past a quarter of an edge (observed on the arrows' 16 px steps: cut 4) or half of it for the oval, and the corner
/// is a quadratic curve through the vertex. Starts after the first vertex.
pub fn rounded_polygon(vertices: &[P], r: f64, limit: f64) -> Path {
    let n = vertices.len();
    let cut: Vec<(P, P, P)> = (0..n).map(|i| {
        let (v, p, q) = (vertices[i], vertices[(i + n - 1) % n], vertices[(i + 1) % n]);
        let (a, b) = ([p[0] - v[0], p[1] - v[1]], [q[0] - v[0], q[1] - v[1]]);
        let or1 = |l: f64| if l == 0.0 { 1.0 } else { l };
        let (la, lb) = (or1(a[0].hypot(a[1])), or1(b[0].hypot(b[1])));
        let angle = ((a[0] * b[0] + a[1] * b[1]) / (la * lb)).clamp(-1.0, 1.0).acos();
        let c = r * (angle / std::f64::consts::FRAC_PI_2).min(1.0);
        let (ci, co) = (c.min(la * limit), c.min(lb * limit)); // each side on its own
        (v, [v[0] + a[0] / la * ci, v[1] + a[1] / la * ci], [v[0] + b[0] / lb * co, v[1] + b[1] / lb * co])
    }).collect();
    let mut d = Path::default();
    d.m(cut[0].2);
    for i in 1..=n {
        let (v, inn, out) = cut[i % n];
        d.l(inn);
        d.q(v, out);
    }
    d.z();
    d
}

/// The vertices of a polygon shape in the box (x, y, w, h), first vertex first.
fn vertices_of(tool: &str, x: f64, y: f64, w: f64, h: f64) -> Option<Vec<P>> {
    let at = |fx: f64, fy: f64| [x + fx * w, y + fy * h];
    let hh = 0.38 * w.min(h);
    Some(match tool {
        "rectangle" | "oval" | "xBox" | "checkBox" => vec![at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)],
        "triangle" => vec![at(0.5, 0.0), at(1.0, 1.0), at(0.0, 1.0)],
        "diamond" => vec![at(0.5, 0.0), at(1.0, 0.5), at(0.5, 1.0), at(0.0, 0.5)],
        "hexagon" => vec![at(0.5, 0.0), at(1.0, 0.25), at(1.0, 0.75), at(0.5, 1.0), at(0.0, 0.75), at(0.0, 0.25)],
        "parallelogram" => vec![[x + hh, y], at(1.0, 0.0), [x + w - hh, y + h], at(0.0, 1.0)],
        "star" => STAR.iter().map(|&[fx, fy]| at(fx, fy)).collect(),
        "blockArrowLeft" => vec![[x + hh, y], [x + hh, y + 0.16 * h], [x + w, y + 0.16 * h], [x + w, y + 0.84 * h], [x + hh, y + 0.84 * h], [x + hh, y + h], at(0.0, 0.5)],
        "blockArrowRight" => vec![at(0.0, 0.16), [x + w - hh, y + 0.16 * h], [x + w - hh, y], at(1.0, 0.5), [x + w - hh, y + h], [x + w - hh, y + 0.84 * h], at(0.0, 0.84)],
        "blockArrowUp" => vec![at(0.5, 0.0), [x + w, y + hh], [x + 0.84 * w, y + hh], at(0.84, 1.0), at(0.16, 1.0), [x + 0.16 * w, y + hh], [x, y + hh]],
        "blockArrowDown" => vec![at(0.16, 0.0), at(0.84, 0.0), [x + 0.84 * w, y + h - hh], [x + w, y + h - hh], at(0.5, 1.0), [x, y + h - hh], [x + 0.16 * w, y + h - hh]],
        _ => return None,
    })
}

/// The closed outline of a shape in the box, and the extra open strokes inside it (the X, the check mark), or None.
pub fn shape_outline(tool: &str, b: &Frame, radius: f64) -> Option<(Path, Option<Path>)> {
    let (x, y, w, h) = (b.x, b.y, b.width, b.height);
    if tool == "ellipse" {
        let mut d = Path::default();
        d.m([x, y + h / 2.0]);
        d.half_ellipse(w / 2.0, h / 2.0, [x + w, y + h / 2.0]);
        d.half_ellipse(w / 2.0, h / 2.0, [x, y + h / 2.0]);
        d.z();
        return Some((d, None));
    }
    if tool == "heart" {
        let at = |fx: f64, fy: f64| [x + fx * w, y + fy * h];
        let mut d = Path::default();
        d.m(at(0.5, 1.0));
        d.c(at(0.375, 0.75), at(0.0, 0.625), at(0.0, 0.3));
        d.c(at(0.0, -0.08), at(0.4625, -0.08), at(0.5, 0.225));
        d.c(at(0.5375, -0.08), at(1.0, -0.08), at(1.0, 0.3));
        d.c(at(1.0, 0.625), at(0.625, 0.75), at(0.5, 1.0));
        d.z();
        return Some((d, None));
    }
    // SPEC_DEVIATION: the cloud is the observed outline (220 points, every second kept) scaled to the box.
    if tool == "cloud" {
        let mut d = Path::default();
        for (i, &[fx, fy]) in CLOUD.iter().enumerate() {
            let p = [x + fx * w, y + fy * h];
            if i == 0 { d.m(p) } else { d.l(p) }
        }
        d.z();
        return Some((d, None));
    }
    let vertices = vertices_of(tool, x, y, w, h)?;
    // Observed on the rectangle (run vela-uat11c): a radius of 126 on 160 x 100 is drawn as 50, half the shorter side.
    let square = matches!(tool, "rectangle" | "xBox" | "checkBox");
    let d = if tool == "oval" {
        rounded_polygon(&vertices, w.min(h) / 2.0, 0.5)
    } else if square {
        rounded_polygon(&vertices, radius.min(w.min(h) / 2.0), 0.5)
    } else {
        rounded_polygon(&vertices, radius, 0.25)
    };
    // Observed at radius 6: the X starts 1.86 px inside the corners; the check mark at fixed fractions of the box.
    let k = 0.31 * radius;
    let mut inner = Path::default();
    match tool {
        "xBox" => {
            inner.m([x + k, y + k]);
            inner.l([x + w - k, y + h - k]);
            inner.m([x + w - k, y + k]);
            inner.l([x + k, y + h - k]);
        }
        "checkBox" => {
            inner.m([x + 0.3719 * w, y + 0.5164 * h]);
            inner.l([x + 0.4744 * w, y + 0.7624 * h]);
            inner.l([x + 0.664 * w, y + 0.2704 * h]);
        }
        _ => return Some((d, None)),
    }
    Some((d, Some(inner)))
}

/// Hatch lines for a fill, clipped by the outline where drawn. Observed: lines 6 px apart at 45 degrees through the box
/// centre, each reaching the box diagonal on both sides of its middle, 2 x ceil(diagonal / 6) + 1 of them; the cross
/// hatch adds the other diagonal set after the first.
pub fn hatch_of(b: &Frame, cross: bool) -> Path {
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let d = b.width.hypot(b.height);
    let n = (d / 6.0).ceil() as i64;
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let mut out = Path::default();
    let mut set = |nx: f64, ny: f64, ux: f64, uy: f64| {
        for k in -n..=n {
            let c = [cx + k as f64 * 6.0 * nx, cy + k as f64 * 6.0 * ny];
            out.m([c[0] - d * ux, c[1] - d * uy]);
            out.l([c[0] + d * ux, c[1] + d * uy]);
        }
    };
    set(s, s, s, -s);
    if cross {
        set(-s, s, s, s);
    }
    out
}

/// The width of a brush outline at the i-th pointer sample. Observed at 3 pt with samples 7.5 px apart: 3.35 at the
/// start, falling by a factor 0.727 per sample towards 2.40 (0.8 x the width), the same at slow and steady speed.
/// SPEC_DEVIATION: with samples 30 px apart the observed fall is a little slower (2.44 at the end); not modelled.
pub fn brush_width(line_width: f64, i: usize) -> f64 {
    line_width * (0.8 + 0.317 * 0.727f64.powi(i as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(d: &str) -> Vec<f64> {
        d.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter(|s| !s.is_empty()).map(|s| (s.parse::<f64>().unwrap() * 100.0).round() / 100.0).collect()
    }
    fn at(tool: &str, w: f64, h: f64) -> Vec<f64> {
        num(&shape_outline(tool, &Frame { x: 0.0, y: 0.0, width: w, height: h }, 6.0).unwrap().0.d)
    }

    #[test]
    fn shape_outlines_are_the_observed_ones_at_160_x_100_and_160_x_50() {
        // From the captured paths, minus the box origin (rounded to 0.01).
        assert_eq!(at("triangle", 160.0, 100.0)[..8], [83.22, 4.03, 157.86, 97.33, 160.0, 100.0, 156.58, 100.0]);
        assert_eq!(at("blockArrowLeft", 160.0, 100.0)[..8], [38.0, 2.48, 38.0, 12.0, 38.0, 16.0, 44.0, 16.0]);
        assert_eq!(at("oval", 160.0, 100.0)[..6], [50.0, 0.0, 110.0, 0.0, 160.0, 0.0]);
        assert_eq!(at("parallelogram", 160.0, 50.0)[..4], [25.0, 0.0, 155.39, 0.0]); // vela-td3: M 9595 10060 for origin 9570
        assert_eq!(at("ellipse", 160.0, 100.0), [0.0, 50.0, 80.0, 50.0, 0.0, 1.0, 0.0, 160.0, 50.0, 80.0, 50.0, 0.0, 1.0, 0.0, 0.0, 50.0]);
        let x = shape_outline("xBox", &Frame { x: 0.0, y: 0.0, width: 160.0, height: 100.0 }, 6.0).unwrap().1.unwrap();
        assert_eq!(num(&x.d), [1.86, 1.86, 158.14, 98.14, 158.14, 1.86, 1.86, 98.14]);
        assert!(shape_outline("nope", &Frame { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }, 6.0).is_none());
        // vela-uat11c: a radius of 126 on the 160 x 100 rectangle is drawn as 50, half the shorter side.
        let big = shape_outline("rectangle", &Frame { x: 0.0, y: 0.0, width: 160.0, height: 100.0 }, 126.0).unwrap().0;
        assert_eq!(num(&big.d)[..8], [50.0, 0.0, 110.0, 0.0, 160.0, 0.0, 160.0, 50.0]);
        assert_eq!(at("rectangle", 160.0, 100.0)[..8], [6.0, 0.0, 154.0, 0.0, 160.0, 0.0, 160.0, 6.0]);
    }

    #[test]
    fn hatch_59_lines_6_px_apart_for_a_160_x_60_box_the_cross_hatch_twice_as_many() {
        let b = Frame { x: 9570.0, y: 9630.0, width: 160.0, height: 60.0 };
        let (one, two) = (hatch_of(&b, false), hatch_of(&b, true));
        assert_eq!((one.d.matches('M').count(), two.d.matches('M').count()), (59, 118));
        assert_eq!(num(&one.d)[..4], [9406.13, 9657.79, 9647.79, 9416.13]);
    }
}
