use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Geometry {
    Point { x: f64, y: f64 },
    LineString(Vec<(f64, f64)>),
    Polygon(Vec<Vec<(f64, f64)>>),
}

#[derive(Debug, Clone)]
pub struct Feature {
    pub id: i64,
    pub geometry: Geometry,
    pub properties: HashMap<String, String>,
}
