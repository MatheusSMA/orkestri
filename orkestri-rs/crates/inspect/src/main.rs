// ork-inspect: drives a running Orkestri started with EGUI_INSPECTION=1 (127.0.0.1:5719, or ORK_INSPECT_ADDR).
//   ork-inspect shot <out.png> [pixels_per_point]   screenshot of the window
//   ork-inspect events '<json array of egui::Event>' inject input and run a frame
//   ork-inspect click <x> <y>                       a primary click at logical point x, y
//   ork-inspect tree                                the AccessKit tree as JSON
//   ork-inspect resize <w> <h>
//   ork-inspect drag <x0> <y0> <x1> <y1> <steps> [primary|middle]   a press, a move per frame, a release (Own, perf runs)
//   ork-inspect type <text> [times]                 one character per frame (Own, perf runs)
use egui_inspection::protocol::{Request, Response, read_handshake, read_message, write_message};
use std::net::TcpStream;

fn connect() -> TcpStream {
    let addr = std::env::var("ORK_INSPECT_ADDR").unwrap_or_else(|_| "127.0.0.1:5719".into());
    let mut stream = TcpStream::connect(&addr).unwrap_or_else(|e| panic!("connect {addr}: {e}"));
    read_handshake(&mut stream).expect("handshake");
    stream
}

fn send(stream: &mut TcpStream, request: Request) -> Response {
    write_message(&mut *stream, &request).expect("send");
    read_message(&mut *stream).expect("reply")
}

fn ask(request: Request) -> Response {
    send(&mut connect(), request)
}

// Own (perf runs 2026-11-19): many frames of input over one connection, each request waits for its frame.
fn frames(batches: Vec<Vec<egui::Event>>) -> Response {
    let mut stream = connect();
    let mut last = Response::Done;
    for events in batches {
        last = send(&mut stream, Request::ApplyEvents { events });
    }
    last
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or_else(|| panic!("missing argument {i}"));
    let num = |i: usize| arg(i).parse::<f32>().expect("number");
    let reply = match arg(0) {
        "shot" => ask(Request::GetScreenshot { pixels_per_point: args.get(2).map(|v| v.parse().expect("ppp")) }),
        "events" => ask(Request::ApplyEvents { events: serde_json::from_str(arg(1)).expect("events json") }),
        "click" => {
            let pos = egui::pos2(num(1), num(2));
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            ask(Request::ApplyEvents { events: vec![egui::Event::PointerMoved(pos), button(true), button(false)] })
        }
        "drag" => {
            let (a, b, steps) = (egui::pos2(num(1), num(2)), egui::pos2(num(3), num(4)), num(5).max(1.0) as usize);
            let button = if args.get(6).map(String::as_str) == Some("middle") { egui::PointerButton::Middle } else { egui::PointerButton::Primary };
            let press = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            let mut batches = vec![vec![egui::Event::PointerMoved(a), press(a, true)]];
            batches.extend((1..=steps).map(|i| vec![egui::Event::PointerMoved(a + (b - a) * (i as f32 / steps as f32))]));
            batches.push(vec![press(b, false)]);
            frames(batches)
        }
        "type" => {
            let times = args.get(2).map_or(1, |v| v.parse().expect("times"));
            frames((0..times).flat_map(|_| arg(1).chars().map(|c| vec![egui::Event::Text(c.to_string())])).collect())
        }
        "tree" => ask(Request::GetTree),
        "resize" => ask(Request::Resize { width: num(1) as u32, height: num(2) as u32 }),
        other => panic!("unknown command {other}"),
    };
    match reply {
        Response::Screenshot(png) => {
            std::fs::write(arg(1), &png.bytes).expect("write png");
            println!("{} {}x{}", arg(1), png.size[0], png.size[1]);
        }
        Response::Tree { step, pixels_per_point, accesskit } => println!("step {step} ppp {pixels_per_point}\n{accesskit:#?}"),
        Response::Error { message } => { eprintln!("error: {message}"); std::process::exit(1) }
        other => println!("{other:?}"),
    }
}
