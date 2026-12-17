// ui/src/drawing: the draw tool. model.rs (model.js), shapes.rs, recognise.rs, bind.rs are pure; layer.rs is
// DrawingLayer.jsx, toolbar.rs DrawToolbar.jsx (with ui/styles/drawing.css). writing.js is `Layer::editing`.
// The canvas keeps a `Layer` and calls in through `View`, marked `// drawing:` in canvas/.
pub mod bind;
pub mod layer;
pub mod model;
pub mod recognise;
pub mod shapes;
pub mod toolbar;

pub use layer::{Layer, View, moved, paint, paste, pressed, released, remove, restore, touched};
