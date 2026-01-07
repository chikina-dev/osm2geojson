use crate::ir::{Feature, Geometry};
use crate::output::OutputWriter;
use crate::output::geojson::{GeoJsonWriterLegacy, StreamingGeoJsonWriter};
use flate2::read::ZlibDecoder;
use js_sys::Function;
use nom::{
    IResult, Parser,
    bytes::complete::take,
    combinator::{flat_map, map},
    multi::fold_many0,
    number::complete::be_u32,
};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

// ... Primitives same as before ...
fn parse_varint(input: &[u8]) -> IResult<&[u8], u64> {
    // (omitted for brevity, assume full copy from previous view/edit or I include it all)
    // To be safe I include ALL.
    if input.is_empty() {
        return Err(nom::Err::Error(nom::error::Error::new(
            input,
            nom::error::ErrorKind::Eof,
        )));
    }
    let mut res = 0u64;
    let mut shift = 0;
    for (i, &b) in input.iter().enumerate() {
        res |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok((&input[i + 1..], res));
        }
        shift += 7;
        if shift > 63 {
            break;
        }
    }
    Err(nom::Err::Error(nom::error::Error::new(
        input,
        nom::error::ErrorKind::TooLarge,
    )))
}

fn parse_sint64(input: &[u8]) -> IResult<&[u8], i64> {
    map(parse_varint, |v| ((v >> 1) as i64) ^ -((v & 1) as i64)).parse(input)
}

fn parse_packed<T, F>(input: &[u8], mut parser: F) -> Vec<T>
where
    F: FnMut(&[u8]) -> IResult<&[u8], T>,
{
    let mut vals = Vec::new();
    let mut i = input;
    while !i.is_empty() {
        if let Ok((rem, v)) = parser(i) {
            vals.push(v);
            i = rem;
        } else {
            break;
        }
    }
    vals
}

enum ProtoVal<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Skip,
}

fn parse_tag(input: &[u8]) -> IResult<&[u8], (u32, ProtoVal<'_>)> {
    let (input, key) = parse_varint(input)?;
    let field = (key >> 3) as u32;
    match key & 0x07 {
        0 => map(parse_varint, |v| (field, ProtoVal::Varint(v))).parse(input),
        2 => map(flat_map(parse_varint, |l| take(l as usize)), |b| {
            (field, ProtoVal::Bytes(b))
        })
        .parse(input),
        1 => map(take(8usize), |_| (field, ProtoVal::Skip)).parse(input),
        5 => map(take(4usize), |_| (field, ProtoVal::Skip)).parse(input),
        _ => Err(nom::Err::Error(nom::error::Error::new(
            input,
            nom::error::ErrorKind::Tag,
        ))),
    }
}

// ... Context ...
struct BlockCtx {
    original_lat: i64,
    original_lon: i64,
    granularity: i32,
    stringtable: Vec<String>,
}
impl BlockCtx {
    fn str(&self, id: u32) -> &str {
        self.stringtable
            .get(id as usize)
            .map(|s| s.as_str())
            .unwrap_or("???")
    }
    fn lat(&self, off: i64) -> f64 {
        1e-9 * (self.original_lat + (self.granularity as i64 * off)) as f64
    }
    fn lon(&self, off: i64) -> f64 {
        1e-9 * (self.original_lon + (self.granularity as i64 * off)) as f64
    }
}
struct NodeCoord {
    id: i64,
    lon: f64,
    lat: f64,
}

// ... Iterator ...
struct PbfBlobIterator<'a> {
    data: &'a [u8],
}
impl<'a> PbfBlobIterator<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }
}

impl<'a> Iterator for PbfBlobIterator<'a> {
    type Item = Result<(BlockCtx, Vec<Vec<u8>>), JsError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.data.is_empty() {
            return None;
        }
        if self.data.len() < 4 {
            self.data = &[];
            return None;
        }

        let (rem, len) = match be_u32::<_, nom::error::Error<&[u8]>>.parse(self.data) {
            Ok(r) => r,
            Err(_) => return Some(Err(JsError::new("Len"))),
        };
        let (rem, head) = match take::<_, _, nom::error::Error<&[u8]>>(len as usize).parse(rem) {
            Ok(r) => r,
            Err(_) => return Some(Err(JsError::new("Head"))),
        };
        let (mut type_, mut dsize) = ("", 0);
        scan_proto(head, |f, v| match (f, v) {
            (1, ProtoVal::Bytes(b)) => type_ = std::str::from_utf8(b).unwrap_or(""),
            (3, ProtoVal::Varint(x)) => dsize = x as usize,
            _ => {}
        });

        let (rem, blob) = match take::<_, _, nom::error::Error<&[u8]>>(dsize).parse(rem) {
            Ok(r) => r,
            Err(_) => return Some(Err(JsError::new("Blob"))),
        };
        self.data = rem;

        if type_ == "OSMData" {
            let (mut raw, mut zlib) = (None, None);
            scan_proto(blob, |f, v| match (f, v) {
                (1, ProtoVal::Bytes(b)) => raw = Some(b),
                (3, ProtoVal::Bytes(b)) => zlib = Some(b),
                _ => {}
            });
            let buf;
            let data_ref = if let Some(r) = raw {
                r
            } else if let Some(z) = zlib {
                buf = {
                    let mut d = Vec::new();
                    if ZlibDecoder::new(Cursor::new(z))
                        .read_to_end(&mut d)
                        .is_err()
                    {
                        return Some(Err(JsError::new("Zlib")));
                    }
                    d
                };
                &buf
            } else {
                return Some(Err(JsError::new("Empty")));
            };

            let (mut ctx, mut groups) = (
                BlockCtx {
                    original_lat: 0,
                    original_lon: 0,
                    granularity: 100,
                    stringtable: Vec::new(),
                },
                Vec::new(),
            );
            scan_proto(data_ref, |f, v| match (f, v) {
                (1, ProtoVal::Bytes(b)) => scan_proto(b, |sf, sv| {
                    if let (1, ProtoVal::Bytes(s)) = (sf, sv) {
                        ctx.stringtable
                            .push(String::from_utf8_lossy(s).into_owned());
                    }
                }),
                (2, ProtoVal::Bytes(g)) => groups.push(g.to_vec()),
                (17, ProtoVal::Varint(x)) => ctx.granularity = x as i32,
                (19, ProtoVal::Varint(x)) => ctx.original_lat = x as i64,
                (20, ProtoVal::Varint(x)) => ctx.original_lon = x as i64,
                _ => {}
            });
            return Some(Ok((ctx, groups)));
        }
        Some(Ok((
            BlockCtx {
                original_lat: 0,
                original_lon: 0,
                granularity: 100,
                stringtable: Vec::new(),
            },
            Vec::new(),
        ))) // Skip header
    }
}

// ... Public API ...

pub fn parse_osm_pbf(data: &[u8], cb: &Function) -> Result<(), JsError> {
    let mut writer = GeoJsonWriterLegacy::new(cb);
    convert_osm_pbf_internal_sync(data, &mut writer)
}

// SYNC Internal
pub fn convert_osm_pbf_internal_sync<W: OutputWriter>(
    data: &[u8],
    writer: &mut W,
) -> Result<(), JsError> {
    let mut needed = Vec::new();
    // web_sys::console::log_1(&JsValue::from_str("Sync Pass 1"));
    for item in PbfBlobIterator::new(data) {
        let (_, groups) = item?;
        for group in &groups {
            scan_proto(group, |f, v| {
                if let (3, ProtoVal::Bytes(b)) = (f, v) {
                    scan_proto(b, |wf, wv| {
                        if let (8, ProtoVal::Bytes(p)) = (wf, wv) {
                            let mut valid = 0i64;
                            needed.extend(parse_packed(p, parse_sint64).into_iter().map(|d| {
                                valid += d;
                                valid
                            }));
                        }
                    });
                }
            });
        }
    }
    needed.sort_unstable();
    needed.dedup();
    writer.begin().map_err(|_| JsError::new("IO Error"))?;
    let mut coords = Vec::with_capacity(needed.len());
    for item in PbfBlobIterator::new(data) {
        let (ctx, groups) = item?;
        for group in &groups {
            process_nodes(&ctx, group, &needed, &mut coords, writer)?;
        }
    }
    coords.sort_unstable_by_key(|c| c.id);
    for item in PbfBlobIterator::new(data) {
        let (ctx, groups) = item?;
        for group in &groups {
            process_ways(&ctx, group, &coords, writer)?;
        }
    }
    writer.end().map_err(|_| JsError::new("IO Error"))
}

// ASYNC Internal (Explicit StreamingGeoJsonWriter)
pub async fn convert_osm_pbf_internal<'a>(
    data: &'a [u8],
    writer: &mut StreamingGeoJsonWriter,
) -> Result<(), JsError> {
    let mut needed = Vec::new();
    let mut i = 0;
    web_sys::console::log_1(&JsValue::from_str("Starting Pass 1: Collecting IDs"));
    for item in PbfBlobIterator::new(data) {
        let (_, groups) = item?;
        for group in &groups {
            scan_proto(group, |f, v| {
                if let (3, ProtoVal::Bytes(b)) = (f, v) {
                    scan_proto(b, |wf, wv| {
                        if let (8, ProtoVal::Bytes(p)) = (wf, wv) {
                            let mut valid = 0i64;
                            needed.extend(parse_packed(p, parse_sint64).into_iter().map(|d| {
                                valid += d;
                                valid
                            }));
                        }
                    });
                }
            });
        }
        i += 1;
        if i % 10 == 0 {
            wait_microtask().await;
        }
    }
    needed.sort_unstable();
    needed.dedup();
    web_sys::console::log_1(&JsValue::from_str(&format!(
        "Pass 1 Done. Needed IDs: {}",
        needed.len()
    )));

    writer.begin().map_err(|_| JsError::new("IO Error"))?;
    writer
        .flush()
        .await
        .map_err(|e| JsError::new(&format!("{:?}", e)))?;

    let mut coords = Vec::with_capacity(needed.len());
    i = 0;
    web_sys::console::log_1(&JsValue::from_str("Starting Pass 2: Processing Nodes"));
    for item in PbfBlobIterator::new(data) {
        let (ctx, groups) = item?;
        for group in &groups {
            process_nodes(&ctx, group, &needed, &mut coords, writer)?;
        }
        writer
            .flush()
            .await
            .map_err(|e| JsError::new(&format!("{:?}", e)))?;
        i += 1;
        if i % 10 == 0 {
            wait_microtask().await;
        }
    }

    // Check main memory?

    coords.sort_unstable_by_key(|c| c.id);
    i = 0;
    for item in PbfBlobIterator::new(data) {
        let (ctx, groups) = item?;
        for group in &groups {
            process_ways(&ctx, group, &coords, writer)?;
        }
        writer
            .flush()
            .await
            .map_err(|e| JsError::new(&format!("{:?}", e)))?;
        i += 1;
        if i % 10 == 0 {
            wait_microtask().await;
        }
    }

    writer.end().map_err(|_| JsError::new("IO Error"))?;
    writer
        .flush()
        .await
        .map_err(|e| JsError::new(&format!("{:?}", e)))?;
    Ok(())
}

// ... Helpers ...

fn process_nodes(
    ctx: &BlockCtx,
    group: &[u8],
    needed: &[i64],
    coords: &mut Vec<NodeCoord>,
    writer: &mut impl OutputWriter,
) -> Result<(), JsError> {
    scan_proto(group, |f, v| {
        if let (2, ProtoVal::Bytes(b)) = (f, v) {
            let (mut ids, mut lats, mut lons, mut keys_vals) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            scan_proto(b, |df, dv| match (df, dv) {
                (1, ProtoVal::Bytes(p)) => ids = parse_packed(p, parse_sint64),
                (8, ProtoVal::Bytes(p)) => lats = parse_packed(p, parse_sint64),
                (9, ProtoVal::Bytes(p)) => lons = parse_packed(p, parse_sint64),
                (10, ProtoVal::Bytes(p)) => {
                    keys_vals = parse_packed(p, |i| map(parse_varint, |x| x as i32).parse(i))
                }
                _ => {}
            });
            let (mut id, mut lat, mut lon, mut kv_i) = (0, 0, 0, 0);
            for i in 0..ids.len() {
                id += ids[i];
                lat += lats[i];
                lon += lons[i];
                if needed.binary_search(&id).is_ok() {
                    coords.push(NodeCoord {
                        id,
                        lon: ctx.lon(lon),
                        lat: ctx.lat(lat),
                    });
                }
                let mut tags = HashMap::new();
                if !keys_vals.is_empty() {
                    while kv_i < keys_vals.len() {
                        let k = keys_vals[kv_i];
                        kv_i += 1;
                        if k == 0 {
                            break;
                        }
                        let v = keys_vals[kv_i];
                        kv_i += 1;
                        tags.insert(ctx.str(k as u32).to_string(), ctx.str(v as u32).to_string());
                    }
                }
                if !tags.is_empty() {
                    let _ = writer.add_feature(&Feature {
                        id,
                        geometry: Geometry::Point {
                            x: ctx.lon(lon),
                            y: ctx.lat(lat),
                        },
                        properties: tags,
                    });
                }
            }
        }
    });
    Ok(())
}

fn process_ways(
    ctx: &BlockCtx,
    group: &[u8],
    coords: &[NodeCoord],
    writer: &mut impl OutputWriter,
) -> Result<(), JsError> {
    scan_proto(group, |f, v| {
        if let (3, ProtoVal::Bytes(b)) = (f, v) {
            let (mut id, mut keys, mut vals, mut refs) = (0, Vec::new(), Vec::new(), Vec::new());
            scan_proto(b, |wf, wv| match (wf, wv) {
                (1, ProtoVal::Varint(v)) => id = v as i64,
                (2, ProtoVal::Bytes(p)) => keys = parse_packed(p, parse_varint),
                (3, ProtoVal::Bytes(p)) => vals = parse_packed(p, parse_varint),
                (8, ProtoVal::Bytes(p)) => {
                    let mut r = 0;
                    refs = parse_packed(p, parse_sint64)
                        .into_iter()
                        .map(|d| {
                            r += d;
                            r
                        })
                        .collect();
                }
                _ => {}
            });
            let line: Vec<_> = refs
                .iter()
                .filter_map(|r| {
                    coords
                        .binary_search_by_key(r, |n| n.id)
                        .ok()
                        .map(|i| (coords[i].lon, coords[i].lat))
                })
                .collect();
            if !line.is_empty() {
                let mut tags = HashMap::new();
                for (k, v) in keys.iter().zip(vals.iter()) {
                    tags.insert(
                        ctx.str(*k as u32).to_string(),
                        ctx.str(*v as u32).to_string(),
                    );
                }
                let is_poly = line.len() > 2
                    && line.first() == line.last()
                    && (tags.contains_key("building")
                        || tags.get("area").map(|s| s.as_str()) == Some("yes"));
                let geom = if is_poly {
                    Geometry::Polygon(vec![line])
                } else {
                    Geometry::LineString(line)
                };
                let _ = writer.add_feature(&Feature {
                    id,
                    geometry: geom,
                    properties: tags,
                });
            }
        }
    });
    Ok(())
}

async fn wait_microtask() {
    let _ = JsFuture::from(js_sys::Promise::resolve(&JsValue::NULL)).await;
}
fn scan_proto<'a, F>(input: &'a [u8], mut cb: F)
where
    F: FnMut(u32, ProtoVal<'a>),
{
    let _ = fold_many0(parse_tag, || (), |_, (k, v)| cb(k, v)).parse(input);
}
