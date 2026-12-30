use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    #[default]
    Move,
    Pen,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Text,
    Pixelate,
}

#[derive(Default, Debug, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct Mark {
    pub tool: Tool,
    pub color: String,
    pub stroke_width: f64,
    pub font_size: f64,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub path: Vec<Point>,
    pub text: String,
}
