use super::thrift::*;
use crate::ir::{Feature, Geometry};
use crate::output::OutputWriter;
use std::io::Write;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::WritableStream;

pub struct GeoParquetWriter {
    // Buffer columns in memory
    ids: Vec<i64>,
    geometries: Vec<Vec<u8>>, // WKB
    tags: Vec<String>,        // JSON string
}

impl GeoParquetWriter {
    pub fn new() -> Self {
        Self {
            ids: Vec::new(),
            geometries: Vec::new(),
            tags: Vec::new(),
        }
    }

    fn to_wkb(&self, geom: &Geometry) -> Vec<u8> {
        let mut wkb = Vec::new();
        // Little Endian
        wkb.push(1); // ByteOrder: Little Endian
        match geom {
            Geometry::Point { x, y } => {
                wkb.extend_from_slice(&1u32.to_le_bytes()); // Point Type
                wkb.extend_from_slice(&x.to_le_bytes());
                wkb.extend_from_slice(&y.to_le_bytes());
            }
            Geometry::LineString(coords) => {
                wkb.extend_from_slice(&2u32.to_le_bytes()); // LineString Type
                wkb.extend_from_slice(&(coords.len() as u32).to_le_bytes());
                for (x, y) in coords {
                    wkb.extend_from_slice(&x.to_le_bytes());
                    wkb.extend_from_slice(&y.to_le_bytes());
                }
            }
            Geometry::Polygon(rings) => {
                wkb.extend_from_slice(&3u32.to_le_bytes()); // Polygon Type
                wkb.extend_from_slice(&(rings.len() as u32).to_le_bytes());
                for ring in rings {
                    wkb.extend_from_slice(&(ring.len() as u32).to_le_bytes());
                    for (x, y) in ring {
                        wkb.extend_from_slice(&x.to_le_bytes());
                        wkb.extend_from_slice(&y.to_le_bytes());
                    }
                }
            }
        }
        wkb
    }

    fn write_column<W: std::io::Write>(
        writer: &mut TrackedWriter<W>,
        col_type: Type,
        data: &[u8],
        num_values: i64,
        path_in_schema: Vec<String>,
    ) -> std::io::Result<ColumnChunk> {
        let start_pos = writer.pos();

        // 1. Prepare Data Page
        let compressed_size = data.len() as i32;
        let uncompressed_size = data.len() as i32;

        let page_header = PageHeader {
            type_: PageType::DataPage,
            uncompressed_page_size: uncompressed_size,
            compressed_page_size: compressed_size,
            crc: None,
            data_page_header: Some(DataPageHeader {
                num_values: num_values as i32,
                encoding: Encoding::Plain,
                definition_level_encoding: Encoding::Plain, // Not used if required
                repetition_level_encoding: Encoding::Plain, // Not used if data is not repeated
                statistics: None,
            }),
            dictionary_page_header: None,
        };

        // Write Page Header
        page_header.write_to(writer)?;

        // Write Data
        writer.write_all(data)?;

        let end_pos = writer.pos();

        let meta = ColumnMetaData {
            type_: col_type,
            encodings: vec![Encoding::Plain],
            path_in_schema: path_in_schema,
            codec: CompressionCodec::Uncompressed,
            num_values,
            total_uncompressed_size: (end_pos - start_pos) as i64,
            total_compressed_size: (end_pos - start_pos) as i64,
            key_value_metadata: None,
            data_page_offset: start_pos as i64,
            index_page_offset: None,
            dictionary_page_offset: None,
        };

        Ok(ColumnChunk {
            file_path: None,
            file_offset: start_pos as i64,
            meta_data: Some(meta),
            offset_index_offset: None,
            offset_index_length: None,
            column_index_offset: None,
            column_index_length: None,
        })
    }

    // New Async end method consuming a WritableStream
    pub async fn end_stream(self, output: WritableStream) -> Result<(), JsValue> {
        let writer = output.get_writer()?;
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            // Write "PAR1" (magic bytes) at start
            let mut tracked = TrackedWriter::new(&mut buffer);
            tracked
                .write_all(b"PAR1")
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
        }

        // We could write incrementally, but here we build the whole file in memory
        // (as we did previously with IoWriter implementation buffering anyway)
        // and then write it all to the stream.
        // Actually, TrackedWriter can wrap a Cursor.

        let mut tracked = TrackedWriter::new(&mut buffer);
        // TrackedWriter initialized with pos=4 because we already wrote 4 bytes?
        // No, we wrote to buffer. TrackedWriter should start at current pos.
        // Wait, TrackedWriter implementation was:
        // pub fn new(inner: W) -> Self { Self { inner, pos: 4 } }
        // It hardcoded 4 assuming PAR1 was written.
        // Let's reuse that logic but coordinate.

        // Re-implement the writing logic here using Cursor

        // 1. Columns
        let num_rows = self.ids.len() as i64;
        let mut columns = Vec::new();

        // Write ID Column
        {
            let mut col_buf = Vec::new();
            for id in &self.ids {
                col_buf.extend_from_slice(&id.to_le_bytes());
            }
            columns.push(
                Self::write_column(
                    &mut tracked,
                    Type::Int64,
                    &col_buf,
                    num_rows,
                    vec!["id".to_string()],
                )
                .map_err(|e| JsValue::from_str(&e.to_string()))?,
            );
        }

        // Write Geometry Column
        {
            let mut col_buf = Vec::new();
            for geom in &self.geometries {
                col_buf.extend_from_slice(&(geom.len() as u32).to_le_bytes());
                col_buf.extend_from_slice(geom);
            }
            columns.push(
                Self::write_column(
                    &mut tracked,
                    Type::ByteArray,
                    &col_buf,
                    num_rows,
                    vec!["geometry".to_string()],
                )
                .map_err(|e| JsValue::from_str(&e.to_string()))?,
            );
        }

        // Write Tags Column
        {
            let mut col_buf = Vec::new();
            for tag in &self.tags {
                col_buf.extend_from_slice(&(tag.len() as u32).to_le_bytes());
                col_buf.extend_from_slice(tag.as_bytes());
            }
            columns.push(
                Self::write_column(
                    &mut tracked,
                    Type::ByteArray,
                    &col_buf,
                    num_rows,
                    vec!["tags".to_string()],
                )
                .map_err(|e| JsValue::from_str(&e.to_string()))?,
            );
        }

        // 2. Metadata
        let schema = vec![
            SchemaElement {
                repetition_type: None, // Root
                name: "schema".to_string(),
                num_children: Some(3),
                ..Default::default()
            },
            SchemaElement {
                type_: Some(Type::Int64),
                repetition_type: Some(FieldRepetitionType::Required),
                name: "id".to_string(),
                ..Default::default()
            },
            SchemaElement {
                type_: Some(Type::ByteArray),
                repetition_type: Some(FieldRepetitionType::Required),
                name: "geometry".to_string(),
                ..Default::default()
            },
            SchemaElement {
                type_: Some(Type::ByteArray),
                repetition_type: Some(FieldRepetitionType::Required),
                name: "tags".to_string(),
                converted_type: Some(ConvertedType::Utf8),
                ..Default::default()
            },
        ];

        let row_group = RowGroup {
            columns,
            total_byte_size: 0, // Should calc but acceptable 0 for now
            num_rows,
            sorting_columns: None,
        };

        let file_meta = FileMetaData {
            version: 1,
            schema,
            num_rows,
            row_groups: vec![row_group],
            key_value_metadata: Some(vec![
                KeyValue { key: "geo".to_string(), value: Some(r#"{"version": "1.1.0", "primary_column": "geometry", "columns": {"geometry": {"encoding": "WKB", "geometry_types": []}}}"#.to_string()) }
            ]),
            created_by: Some("osm2geojson-wasm custom writer".to_string()),
        };

        let start_footer = tracked.pos();
        file_meta
            .write_to(&mut tracked)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let end_footer = tracked.pos();
        let footer_len = (end_footer - start_footer) as u32;

        tracked
            .write_all(&footer_len.to_le_bytes())
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        tracked
            .write_all(b"PAR1")
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        // Flush buffer to stream
        let data = buffer.into_inner();
        let uint8_array = js_sys::Uint8Array::from(&data[..]);
        JsFuture::from(writer.write_with_chunk(&uint8_array)).await?;
        JsFuture::from(writer.close()).await?;

        Ok(())
    }
}

pub struct TrackedWriter<W> {
    inner: W,
    pos: u64,
}

impl<W: std::io::Write> TrackedWriter<W> {
    pub fn new(inner: W) -> Self {
        // Assume starts at 4 (because we manually wrote PAR1 to buffer before creating TrackedWriter)
        // Or we should manage it better.
        // In end_stream, we write PAR1 to buffer, then create TrackedWriter.
        // So buffer has 4 bytes.
        Self { inner, pos: 4 }
    }

    pub fn pos(&self) -> u64 {
        self.pos
    }
}

impl<W: std::io::Write> std::io::Write for TrackedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.pos += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl OutputWriter for GeoParquetWriter {
    fn begin(&mut self) -> Result<(), JsValue> {
        Ok(())
    }

    fn add_feature(&mut self, feature: &Feature) -> Result<(), JsValue> {
        self.ids.push(feature.id);
        self.geometries.push(self.to_wkb(&feature.geometry));

        // Simple JSON serialization for tags
        let mut props_json = Vec::new();
        for (k, v) in &feature.properties {
            props_json.push(format!(
                "\"{}\": \"{}\"",
                k.replace('"', "\\\""),
                v.replace('"', "\\\"")
            ));
        }
        let json_str = format!("{{{}}}", props_json.join(","));
        self.tags.push(json_str);

        Ok(())
    }

    fn end(&mut self) -> Result<(), JsValue> {
        // OutputWriter trait end() is synchronous and returns Result<(), JsValue>.
        // We cannot use it for async stream writing easily unless we spawn a future or the trait allows async.
        // The trait is defined in `mod.rs` as sync.
        // We might need to bypass the OutputWriter trait for the final step,
        // OR we change the trait to be async (but that affects GeoJsonWriter too).
        // Alternatives:
        // 1. `end()` just finalizes in-memory structure?
        // No, we need to write to stream.
        // The caller (lib.rs) will call `end_stream` explicitly instead of `end`.
        Ok(())
    }
}
