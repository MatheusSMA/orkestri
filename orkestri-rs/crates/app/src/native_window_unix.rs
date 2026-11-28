// Own (owner request 2026-11-27, BUGS #353): Linux: an app extension's program runs in a window of its own; taking
// its window into the card (native_window.rs, Windows' window styles and regions) is not done here yet. The same
// calls as on Windows, so the cards and the bridge work unchanged: no window is ever caught.
#![allow(dead_code)]
use crate::App;
use eframe::egui::{self, LayerId, Rect, layers::ShapeIdx};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Place {
    pub at: [i32; 4],
    pub region: Vec<[i32; 4]>,
    pub radius: i32,
    pub shown: bool,
    pub input: bool,
}

pub struct Host;

impl Host {
    pub fn new(_pid: u32, _card: &str) -> Host {
        Host
    }
    pub fn found(&self) -> bool {
        false
    }
    pub fn set(&self, _place: Place) {}
}

pub fn grab(_card: &str, _window: isize) {}

pub fn grabbed(_card: &str) -> Option<bool> {
    None
}

pub fn program_of_card(_card: &str) -> Option<String> {
    None
}

pub fn mute(_program: &str, _on: bool) {}

pub fn release(_card: &str) {}

pub fn release_all() {}

/// The windows that could be taken into a card: none on Linux yet.
pub fn open_windows() -> Vec<(isize, String, String)> {
    vec![]
}

pub fn window_of(_card: &str) -> isize {
    0
}

pub fn type_line(_card: &str, _line: &str, _enter: bool) -> Result<(), String> {
    Err("typing into an app's window is not available on Linux yet".into())
}

pub fn inject(_events: Vec<egui::Event>) {}

pub struct Want {
    pub card: String,
    pub zoom: f32,
    pub page: Rect,
    pub clip: Rect,
    pub radius: f32,
    pub layer: LayerId,
    pub fill: ShapeIdx,
    pub input: bool,
}

pub fn want(_w: Want) {}

pub fn frame(_app: &mut App, _ui: &egui::Ui) {}
