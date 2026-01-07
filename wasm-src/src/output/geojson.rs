use super::OutputWriter;
use crate::ir::{Feature, Geometry};
use js_sys::Function;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

pub enum WriterTarget<'a> {
    Callback(&'a Function),
    Buffer(Vec<String>),
    Stream(web_sys::WritableStreamDefaultWriter), // Unused if StreamingGeoJsonWriter separate
}

pub struct GeoJsonWriter<'a> {
    target: WriterTarget<'a>,
    first: bool,
}

impl<'a> GeoJsonWriter<'a> {
    pub fn new(callback: &'a Function) -> Self {
        Self {
            target: WriterTarget::Callback(callback),
            first: true,
        }
    }

    pub fn new_buffer() -> Self {
        Self {
            target: WriterTarget::Buffer(Vec::new()),
            first: true,
        }
    }

    // Helper to escape (kept private/local)
    fn emit(&mut self, s: &str) -> Result<(), JsValue> {
        match &mut self.target {
            WriterTarget::Callback(cb) => {
                let this = JsValue::NULL;
                cb.call1(&this, &JsValue::from_str(s))?;
            }
            WriterTarget::Buffer(buf) => {
                buf.push(s.to_string());
            }
            _ => {}
        }
        Ok(())
    }
}

impl<'a> OutputWriter for GeoJsonWriter<'a> {
    fn begin(&mut self) -> Result<(), JsValue> {
        self.emit(r#"{"type": "FeatureCollection", "features": ["#)
    }

    fn add_feature(&mut self, feature: &Feature) -> Result<(), JsValue> {
        let json = to_json_helper(feature);
        let prefix = if self.first {
            self.first = false;
            ""
        } else {
            ","
        };
        self.emit(&format!("{}{}", prefix, json))
    }

    fn end(&mut self) -> Result<(), JsValue> {
        self.emit("]}")
    }
}

// Streaming Writer - No Lifetime Needed
pub struct StreamingGeoJsonWriter {
    writer: web_sys::WritableStreamDefaultWriter,
    buffer: Vec<String>,
    first: bool,
}

impl StreamingGeoJsonWriter {
    pub fn new(stream: web_sys::WritableStream) -> Result<Self, JsValue> {
        let writer = stream.get_writer()?;
        Ok(Self {
            writer,
            buffer: Vec::new(),
            first: true,
        })
    }

    pub async fn flush(&mut self) -> Result<(), JsValue> {
        if self.buffer.is_empty() {
            return Ok(());
        }

        let chunk_size = 100;
        for chunk in self.buffer.chunks(chunk_size) {
            let chunk_str = chunk.join("");
            let chunk_data = js_sys::Uint8Array::from(chunk_str.as_bytes());
            JsFuture::from(self.writer.write_with_chunk(&chunk_data)).await?;
        }
        self.buffer.clear();
        Ok(())
    }
}

impl OutputWriter for StreamingGeoJsonWriter {
    fn begin(&mut self) -> Result<(), JsValue> {
        self.buffer
            .push(r#"{"type": "FeatureCollection", "features": ["#.to_string());
        Ok(())
    }

    fn add_feature(&mut self, feature: &Feature) -> Result<(), JsValue> {
        let json = to_json_helper(feature);
        let prefix = if self.first {
            self.first = false;
            ""
        } else {
            ","
        };
        self.buffer.push(format!("{}{}", prefix, json));
        Ok(())
    }

    fn end(&mut self) -> Result<(), JsValue> {
        self.buffer.push("]}".to_string());
        Ok(())
    }
}

// Logic Helper
pub fn to_json_helper(feature: &Feature) -> String {
    let geom_json = match &feature.geometry {
        Geometry::Point { x, y } => {
            format!(r#"{{"type": "Point", "coordinates": [{},{}]}}"#, x, y)
        }
        Geometry::LineString(coords) => {
            let coords_str = coords
                .iter()
                .map(|(x, y)| format!("[{},{}]", x, y))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                r#"{{"type": "LineString", "coordinates": [{}]}}"#,
                coords_str
            )
        }
        Geometry::Polygon(rings) => {
            let rings_str = rings
                .iter()
                .map(|ring| {
                    let ring_str = ring
                        .iter()
                        .map(|(x, y)| format!("[{},{}]", x, y))
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("[{}]", ring_str)
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(r#"{{"type": "Polygon", "coordinates": [{}]}}"#, rings_str)
        }
    };

    let mut props_json = Vec::new();
    for (k, v) in &feature.properties {
        props_json.push(format!(
            "\"{}\": \"{}\"",
            escape_json_string(k),
            escape_json_string(v)
        ));
    }

    format!(
        r#"{{"type": "Feature", "geometry": {}, "id": {}, "properties": {{{}}}}}"#,
        geom_json,
        feature.id,
        props_json.join(",")
    )
}

// Legacy for Callback (Sync)
pub struct GeoJsonWriterLegacy<'a> {
    callback: &'a Function,
    first: bool,
}

impl<'a> GeoJsonWriterLegacy<'a> {
    pub fn new(callback: &'a Function) -> Self {
        Self {
            callback,
            first: true,
        }
    }
}

impl<'a> OutputWriter for GeoJsonWriterLegacy<'a> {
    fn begin(&mut self) -> Result<(), JsValue> {
        let this = JsValue::NULL;
        self.callback.call1(
            &this,
            &JsValue::from_str(r#"{"type": "FeatureCollection", "features": ["#),
        )?;
        Ok(())
    }
    fn add_feature(&mut self, feature: &Feature) -> Result<(), JsValue> {
        let json = to_json_helper(feature);
        let prefix = if self.first {
            self.first = false;
            ""
        } else {
            ","
        };
        let s = format!("{}{}", prefix, json);
        let this = JsValue::NULL;
        self.callback.call1(&this, &JsValue::from_str(&s))?;
        Ok(())
    }
    fn end(&mut self) -> Result<(), JsValue> {
        let this = JsValue::NULL;
        self.callback.call1(&this, &JsValue::from_str("]}"))?;
        Ok(())
    }
}

fn escape_json_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}
