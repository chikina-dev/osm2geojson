use crate::output::OutputWriter;
use crate::output::geojson::GeoJsonWriterLegacy;
use js_sys::Function;
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::{tag, take_until, take_while1},
    character::complete::{char, multispace0},
    combinator::{map, value},
    multi::many0,
    sequence::delimited,
};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

// Public API
pub fn parse_osm_xml(xml: &str, cb: &Function) -> Result<(), JsError> {
    convert_osm_xml_internal(xml, &mut GeoJsonWriterLegacy::new(cb), &mut HashMap::new())
}

pub fn convert_osm_xml_internal<W: OutputWriter>(
    xml_content: &str,
    writer: &mut W,
    nodes: &mut HashMap<i64, (f64, f64)>,
) -> Result<(), JsError> {
    let mut input = xml_content;
    writer.begin().map_err(|_| JsError::new("IO Error"))?;

    // Naive iterative parser using nom combinators on the fly
    // We skip until we find a relevant tag
    loop {
        input = input.trim_start();
        if input.is_empty() {
            break;
        }

        if let Ok((rem, _)) = parse_xml_header(input) {
            input = rem;
            continue;
        }

        // Try parsing <node>
        if let Ok((rem, node_data)) = parse_node_tag(input) {
            input = rem;
            nodes.insert(node_data.id, (node_data.lon, node_data.lat));
            if !node_data.tags.is_empty() {
                let _ = writer.add_feature(&crate::ir::Feature {
                    id: node_data.id,
                    geometry: crate::ir::Geometry::Point {
                        x: node_data.lon,
                        y: node_data.lat,
                    },
                    properties: node_data.tags,
                });
            }
            continue;
        }

        // Try parsing <way>
        if let Ok((rem, way_data)) = parse_way_tag(input) {
            input = rem;
            let mut way_coords = Vec::new();
            for ref_id in way_data.refs {
                if let Some(&coords) = nodes.get(&ref_id) {
                    way_coords.push(coords);
                }
            }

            if !way_coords.is_empty() && !way_data.tags.is_empty() {
                let geometry = if way_coords.len() > 2 && way_coords.first() == way_coords.last() {
                    crate::ir::Geometry::Polygon(vec![way_coords])
                } else {
                    crate::ir::Geometry::LineString(way_coords)
                };
                let _ = writer.add_feature(&crate::ir::Feature {
                    id: way_data.id,
                    geometry,
                    properties: way_data.tags,
                });
            }
            continue;
        }

        // Skip irrelevant tags (e.g., <relation>, <member>, <bounds>, comments)
        // We just skip to next '<'
        if let Some(pos) = input[1..].find('<') {
            input = &input[pos + 1..];
        } else {
            break;
        }
    }

    writer.end().map_err(|_| JsError::new("IO Error"))?;
    Ok(())
}

// --- Nom Parsers ---

#[derive(Debug)]
struct NodeData {
    id: i64,
    lat: f64,
    lon: f64,
    tags: HashMap<String, String>,
}

#[derive(Debug)]
struct WayData {
    id: i64,
    refs: Vec<i64>,
    tags: HashMap<String, String>,
}

// Helper: Parse attributes key="value"
fn parse_attr(input: &str) -> IResult<&str, (&str, &str)> {
    let (input, key) =
        take_while1(|c: char| c.is_alphanumeric() || c == ':' || c == '_').parse(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = char('=').parse(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, val) = delimited(char('"'), take_until("\""), char('"')).parse(input)?;
    Ok((input, (key, val)))
}

fn parse_attrs(input: &str) -> IResult<&str, HashMap<String, String>> {
    let mut map = HashMap::new();
    let mut i = input;
    loop {
        i = i.trim_start();
        if let Ok((rem, (k, v))) = parse_attr(i) {
            map.insert(k.to_string(), v.to_string());
            i = rem;
        } else {
            break;
        }
    }
    Ok((i, map))
}

// <node ... /> or <node ...> ... </node>
fn parse_node_tag(input: &str) -> IResult<&str, NodeData> {
    let (input, _) = tag("<node").parse(input)?;
    let (input, _) = multispace0.parse(input)?;

    // We need to parse attributes BEFORE checking for /> or >
    // Attribute parser consumes until it fails.
    let (input, attrs) = parse_attrs(input)?;
    let (input, _) = multispace0.parse(input)?;

    let (input, self_closing) =
        alt((value(true, tag("/>")), value(false, tag(">")))).parse(input)?;

    let id = attrs.get("id").and_then(|s| s.parse().ok()).unwrap_or(0);
    let lat = attrs.get("lat").and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let lon = attrs.get("lon").and_then(|s| s.parse().ok()).unwrap_or(0.0);

    let mut tags = HashMap::new();

    if !self_closing {
        // Parse children (<tag>) until </node>
        let (rem, children_tags) = many0(parse_child_tag).parse(input)?;
        let (rem, _) = take_until("</node>").parse(rem)?; // Skip anything else
        let (rem, _) = tag("</node>").parse(rem)?;

        for t in children_tags {
            tags.insert(t.0, t.1);
        }
        return Ok((rem, NodeData { id, lat, lon, tags }));
    }

    Ok((input, NodeData { id, lat, lon, tags }))
}

// <way ...> ... </way>
fn parse_way_tag(input: &str) -> IResult<&str, WayData> {
    let (input, _) = tag("<way").parse(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, attrs) = parse_attrs(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = tag(">").parse(input)?; // Ways usually have children

    let id = attrs.get("id").and_then(|s| s.parse().ok()).unwrap_or(0);

    // Parse children: <nd> or <tag>
    let (input, children) = many0(alt((
        map(parse_nd_tag, Child::Nd),
        map(parse_child_tag, |(k, v)| Child::Tag(k, v)),
        // Ignore other children or skipped text
        map(take_while1(|c: char| c.is_whitespace()), |_| Child::Skip),
    )))
    .parse(input)?;

    let (input, _) = take_until("</way>").parse(input)?;
    let (input, _) = tag("</way>").parse(input)?;

    let mut refs = Vec::new();
    let mut tags = HashMap::new();

    for child in children {
        match child {
            Child::Nd(r) => refs.push(r),
            Child::Tag(k, v) => {
                tags.insert(k, v);
            }
            _ => {}
        }
    }

    Ok((input, WayData { id, refs, tags }))
}

enum Child {
    Nd(i64),
    Tag(String, String),
    Skip,
}

fn parse_nd_tag(input: &str) -> IResult<&str, i64> {
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = tag("<nd").parse(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, attrs) = parse_attrs(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = tag("/>").parse(input)?;

    let r = attrs.get("ref").and_then(|s| s.parse().ok()).unwrap_or(0);
    Ok((input, r))
}

fn parse_child_tag(input: &str) -> IResult<&str, (String, String)> {
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = tag("<tag").parse(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, attrs) = parse_attrs(input)?;
    let (input, _) = multispace0.parse(input)?;
    let (input, _) = tag("/>").parse(input)?;

    let k = attrs.get("k").cloned().unwrap_or_default();
    let v = attrs.get("v").cloned().unwrap_or_default();
    Ok((input, (k, v)))
}

fn parse_xml_header(input: &str) -> IResult<&str, ()> {
    let (input, _) = tag("<?xml").parse(input)?;
    let (input, _) = take_until("?>").parse(input)?;
    let (input, _) = tag("?>").parse(input)?;
    Ok((input, ()))
}
