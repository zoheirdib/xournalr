use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NotesDoc { pub pages: Vec<NotesPage> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NotesPage { pub width: f32, pub height: f32, pub layers: Vec<Layer> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Layer { pub name: String, pub visible: bool, pub strokes: Vec<Stroke> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ToolKind { Pen, Highlighter, Eraser }

impl Default for ToolKind { fn default() -> Self { Self::Pen } }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Stroke { pub tool: ToolKind, pub color: u32, pub width: f32, pub points: Vec<StrokePoint> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StrokePoint { pub x: f32, pub y: f32, pub p: f32, pub t: u64 }

impl NotesDoc { pub fn new() -> Self { Self { pages: vec![] } } }
