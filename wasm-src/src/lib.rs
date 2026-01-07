use wasm_bindgen::prelude::*;

pub mod ir;
pub mod osm;
pub mod output;

use output::OutputWriter; // Import trait for .end()

#[wasm_bindgen]
pub fn convert_osm_xml(xml_content: &str, callback: &js_sys::Function) -> Result<(), JsError> {
    osm::xml::parse_osm_xml(xml_content, callback)
}

#[wasm_bindgen]
pub fn convert_osm_pbf(pbf_data: &[u8], callback: &js_sys::Function) -> Result<(), JsError> {
    console_error_panic_hook::set_once();
    osm::pbf::parse_osm_pbf(pbf_data, callback)
}

#[wasm_bindgen]
pub async fn convert_osm_xml_to_geojson_stream(
    xml_content: &str,
    output: web_sys::WritableStream,
) -> Result<(), JsValue> {
    use output::geojson::StreamingGeoJsonWriter;

    let mut writer = StreamingGeoJsonWriter::new(output)?;
    let mut nodes = std::collections::HashMap::new();

    osm::xml::convert_osm_xml_internal(xml_content, &mut writer, &mut nodes)?;

    // XML parser is sync, flush after.
    writer.flush().await?;
    writer.end()?;
    writer.flush().await?;

    Ok(())
}

#[wasm_bindgen]
pub async fn convert_osm_pbf_to_geojson_stream(
    pbf_data: &[u8],
    output: web_sys::WritableStream,
) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    use output::geojson::StreamingGeoJsonWriter;

    let mut writer = StreamingGeoJsonWriter::new(output)?;
    // Async Streaming with Flush
    osm::pbf::convert_osm_pbf_internal(pbf_data, &mut writer)
        .await
        .map_err(|e| JsValue::from(e))?;

    Ok(())
}

#[wasm_bindgen]
pub async fn convert_osm_xml_to_geoparquet(
    xml_content: &str,
    output: web_sys::WritableStream,
) -> Result<(), JsValue> {
    use output::parquet::writer::GeoParquetWriter;

    let mut writer = GeoParquetWriter::new();
    let mut nodes = std::collections::HashMap::new();

    osm::xml::convert_osm_xml_internal(xml_content, &mut writer, &mut nodes)?;

    writer.end_stream(output).await
}

#[wasm_bindgen]
pub async fn convert_osm_pbf_to_geoparquet(
    pbf_data: &[u8],
    output: web_sys::WritableStream,
) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    use output::parquet::writer::GeoParquetWriter;

    let mut writer = GeoParquetWriter::new();
    // Use Sync version for Parquet as it buffers internal structure anyway.
    osm::pbf::convert_osm_pbf_internal_sync(pbf_data, &mut writer).map_err(|e| JsValue::from(e))?;

    writer.end_stream(output).await
}
