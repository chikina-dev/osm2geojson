use std::io::{self, Write};

pub trait TSerializable {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()>;
}

// Compact Protocol Types
pub const T_STOP: u8 = 0;
pub const T_TRUE: u8 = 1;
pub const T_FALSE: u8 = 2;
pub const T_BYTE: u8 = 3;
pub const T_I16: u8 = 4;
pub const T_I32: u8 = 5;
pub const T_I64: u8 = 6;
pub const T_DOUBLE: u8 = 7;
pub const T_BINARY: u8 = 8;
pub const T_LIST: u8 = 9;
pub const T_SET: u8 = 10;
pub const T_MAP: u8 = 11;
pub const T_STRUCT: u8 = 12;

pub fn write_varint<W: Write>(w: &mut W, n: i64) -> io::Result<()> {
    // ZigZag encoding for signed integers
    let mut encoded = ((n << 1) ^ (n >> 63)) as u64;
    loop {
        if (encoded & !0x7F) == 0 {
            w.write_all(&[encoded as u8])?;
            return Ok(());
        } else {
            w.write_all(&[(encoded as u8) | 0x80])?;
            encoded >>= 7;
        }
    }
}

pub fn write_uvarint<W: Write>(w: &mut W, mut n: u64) -> io::Result<()> {
    loop {
        if (n & !0x7F) == 0 {
            w.write_all(&[n as u8])?;
            return Ok(());
        } else {
            w.write_all(&[(n as u8) | 0x80])?;
            n >>= 7;
        }
    }
}

pub fn write_field_begin<W: Write>(
    w: &mut W,
    type_id: u8,
    field_id: i16,
    last_field_id: i16,
) -> io::Result<()> {
    if field_id > last_field_id && field_id - last_field_id <= 15 {
        let delta = (field_id - last_field_id) as u8;
        w.write_all(&[(delta << 4) | type_id])
    } else {
        w.write_all(&[type_id])?;
        write_varint(w, field_id as i64)
    }
}

pub fn write_bool_field<W: Write>(
    w: &mut W,
    value: bool,
    field_id: i16,
    last_field_id: i16,
) -> io::Result<()> {
    let type_id = if value { T_TRUE } else { T_FALSE };
    write_field_begin(w, type_id, field_id, last_field_id)
}

pub fn write_string<W: Write>(w: &mut W, s: &str) -> io::Result<()> {
    write_uvarint(w, s.len() as u64)?;
    w.write_all(s.as_bytes())
}

pub fn write_binary<W: Write>(w: &mut W, b: &[u8]) -> io::Result<()> {
    write_uvarint(w, b.len() as u64)?;
    w.write_all(b)
}

pub fn write_i32<W: Write>(w: &mut W, v: i32) -> io::Result<()> {
    write_varint(w, v as i64)
}

pub fn write_i64<W: Write>(w: &mut W, v: i64) -> io::Result<()> {
    write_varint(w, v)
}

pub fn write_list_begin<W: Write>(w: &mut W, elem_type: u8, size: usize) -> io::Result<()> {
    if size <= 14 {
        w.write_all(&[((size as u8) << 4) | elem_type])
    } else {
        w.write_all(&[0xF0 | elem_type])?;
        write_uvarint(w, size as u64)
    }
}

// --- Parquet Metadata Structures ---

#[derive(Debug, Clone, Copy)]
pub enum Type {
    Boolean = 0,
    Int32 = 1,
    Int64 = 2,
    Int96 = 3,
    Float = 4,
    Double = 5,
    ByteArray = 6,
    FixedLenByteArray = 7,
}

#[derive(Debug, Clone, Copy)]
pub enum ConvertedType {
    Utf8 = 0,
    Map = 1,
    MapKeyValue = 2,
    List = 3,
    // ... others if needed
}

#[derive(Debug, Clone, Copy)]
pub enum FieldRepetitionType {
    Required = 0,
    Optional = 1,
    Repeated = 2,
}

#[derive(Debug, Clone, Copy)]
pub enum Encoding {
    Plain = 0,
    // ... others if needed
}

#[derive(Debug, Clone, Copy)]
pub enum CompressionCodec {
    Uncompressed = 0,
    Snappy = 1,
    Gzip = 2,
    Lzo = 3,
    Brotli = 4,
    Lz4 = 5,
    Zstd = 6,
}

#[derive(Debug, Default)]
pub struct SchemaElement {
    pub type_: Option<Type>,
    pub type_length: Option<i32>,
    pub repetition_type: Option<FieldRepetitionType>,
    pub name: String,
    pub num_children: Option<i32>,
    pub converted_type: Option<ConvertedType>,
    pub scale: Option<i32>,
    pub precision: Option<i32>,
    pub field_id: Option<i32>,
    // logicalType unimplemented for now
}

impl TSerializable for SchemaElement {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: type
        if let Some(t) = self.type_ {
            write_field_begin(w, T_I32, 1, last_id)?;
            write_i32(w, t as i32)?;
            last_id = 1;
        }

        // 2: type_length
        if let Some(tl) = self.type_length {
            write_field_begin(w, T_I32, 2, last_id)?;
            write_i32(w, tl)?;
            last_id = 2;
        }

        // 3: repetition_type
        if let Some(rt) = self.repetition_type {
            write_field_begin(w, T_I32, 3, last_id)?;
            write_i32(w, rt as i32)?;
            last_id = 3;
        }

        // 4: name (Required)
        write_field_begin(w, T_BINARY, 4, last_id)?;
        write_string(w, &self.name)?;
        last_id = 4;

        // 5: num_children
        if let Some(nc) = self.num_children {
            write_field_begin(w, T_I32, 5, last_id)?;
            write_i32(w, nc)?;
            last_id = 5;
        }

        // 6: converted_type
        if let Some(ct) = self.converted_type {
            write_field_begin(w, T_I32, 6, last_id)?;
            write_i32(w, ct as i32)?;
            last_id = 6;
        }

        // ...

        w.write_all(&[T_STOP])
    }
}

pub struct RowGroup {
    pub columns: Vec<ColumnChunk>,
    pub total_byte_size: i64,
    pub num_rows: i64,
    pub sorting_columns: Option<Vec<SortingColumn>>,
}

impl TSerializable for RowGroup {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: columns
        if !self.columns.is_empty() {
            write_field_begin(w, T_LIST, 1, last_id)?;
            write_list_begin(w, T_STRUCT, self.columns.len())?;
            for col in &self.columns {
                col.write_to(w)?;
            }
            last_id = 1;
        }

        // 2: total_byte_size
        write_field_begin(w, T_I64, 2, last_id)?;
        write_i64(w, self.total_byte_size)?;
        last_id = 2;

        // 3: num_rows
        write_field_begin(w, T_I64, 3, last_id)?;
        write_i64(w, self.num_rows)?;
        last_id = 3;

        w.write_all(&[T_STOP])
    }
}

pub struct ColumnChunk {
    pub file_path: Option<String>,
    pub file_offset: i64,
    pub meta_data: Option<ColumnMetaData>,
    pub offset_index_offset: Option<i64>,
    pub offset_index_length: Option<i32>,
    pub column_index_offset: Option<i64>,
    pub column_index_length: Option<i32>,
    // crypto_metadata
    // encrypted_column_metadata
}

impl TSerializable for ColumnChunk {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: file_path
        if let Some(ref s) = self.file_path {
            write_field_begin(w, T_BINARY, 1, last_id)?;
            write_string(w, s)?;
            last_id = 1;
        }

        // 2: file_offset
        write_field_begin(w, T_I64, 2, last_id)?;
        write_i64(w, self.file_offset)?;
        last_id = 2;

        // 3: meta_data
        if let Some(ref md) = self.meta_data {
            write_field_begin(w, T_STRUCT, 3, last_id)?;
            md.write_to(w)?;
            last_id = 3;
        }

        w.write_all(&[T_STOP])
    }
}

pub struct ColumnMetaData {
    pub type_: Type,
    pub encodings: Vec<Encoding>,
    pub path_in_schema: Vec<String>,
    pub codec: CompressionCodec,
    pub num_values: i64,
    pub total_uncompressed_size: i64,
    pub total_compressed_size: i64,
    pub key_value_metadata: Option<Vec<KeyValue>>,
    pub data_page_offset: i64,
    pub index_page_offset: Option<i64>,
    pub dictionary_page_offset: Option<i64>,
    // statistics
    // encoding_stats
    // bloom_filter_offset
    // bloom_filter_length
    // size_statistics
}

impl TSerializable for ColumnMetaData {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: type
        write_field_begin(w, T_I32, 1, last_id)?;
        write_i32(w, self.type_ as i32)?;
        last_id = 1;

        // 2: encodings
        if !self.encodings.is_empty() {
            write_field_begin(w, T_LIST, 2, last_id)?;
            write_list_begin(w, T_I32, self.encodings.len())?;
            for enc in &self.encodings {
                write_i32(w, *enc as i32)?;
            }
            last_id = 2;
        }

        // 3: path_in_schema
        if !self.path_in_schema.is_empty() {
            write_field_begin(w, T_LIST, 3, last_id)?;
            write_list_begin(w, T_BINARY, self.path_in_schema.len())?;
            for p in &self.path_in_schema {
                write_string(w, p)?;
            }
            last_id = 3;
        }

        // 4: codec
        write_field_begin(w, T_I32, 4, last_id)?;
        write_i32(w, self.codec as i32)?;
        last_id = 4;

        // 5: num_values
        write_field_begin(w, T_I64, 5, last_id)?;
        write_i64(w, self.num_values)?;
        last_id = 5;

        // 6: total_uncompressed_size
        write_field_begin(w, T_I64, 6, last_id)?;
        write_i64(w, self.total_uncompressed_size)?;
        last_id = 6;

        // 7: total_compressed_size
        write_field_begin(w, T_I64, 7, last_id)?;
        write_i64(w, self.total_compressed_size)?;
        last_id = 7;

        // 9: data_page_offset
        write_field_begin(w, T_I64, 9, last_id)?;
        write_i64(w, self.data_page_offset)?;
        last_id = 9;

        // 10: index_page_offset
        if let Some(off) = self.index_page_offset {
            write_field_begin(w, T_I64, 10, last_id)?;
            write_i64(w, off)?;
            last_id = 10;
        }

        // 11: dictionary_page_offset
        if let Some(off) = self.dictionary_page_offset {
            write_field_begin(w, T_I64, 11, last_id)?;
            write_i64(w, off)?;
            // last_id = 11; // Last field, can stay commented if truly last
        }

        w.write_all(&[T_STOP])
    }
}

pub struct KeyValue {
    pub key: String,
    pub value: Option<String>,
}

impl TSerializable for KeyValue {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        write_field_begin(w, T_BINARY, 1, last_id)?;
        write_string(w, &self.key)?;
        last_id = 1;

        if let Some(ref v) = self.value {
            write_field_begin(w, T_BINARY, 2, last_id)?;
            write_string(w, v)?;
            // last_id = 2; // Last field
        }

        w.write_all(&[T_STOP])
    }
}

pub struct SortingColumn {
    pub column_idx: i32,
    pub descending: bool,
    pub nulls_first: bool,
}

pub struct FileMetaData {
    pub version: i32,
    pub schema: Vec<SchemaElement>,
    pub num_rows: i64,
    pub row_groups: Vec<RowGroup>,
    pub key_value_metadata: Option<Vec<KeyValue>>,
    pub created_by: Option<String>,
    // column_orders
    // encryption_algorithm
    // footer_signing_key_metadata
}

impl TSerializable for FileMetaData {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: version
        write_field_begin(w, T_I32, 1, last_id)?;
        write_i32(w, self.version)?;
        last_id = 1;

        // 2: schema (Required)
        write_field_begin(w, T_LIST, 2, last_id)?;
        write_list_begin(w, T_STRUCT, self.schema.len())?;
        for s in &self.schema {
            s.write_to(w)?;
        }
        last_id = 2;

        // 3: num_rows
        write_field_begin(w, T_I64, 3, last_id)?;
        write_i64(w, self.num_rows)?;
        last_id = 3;

        // 4: row_groups
        if !self.row_groups.is_empty() {
            write_field_begin(w, T_LIST, 4, last_id)?;
            write_list_begin(w, T_STRUCT, self.row_groups.len())?;
            for rg in &self.row_groups {
                rg.write_to(w)?;
            }
            last_id = 4;
        }

        // 5: key_value_metadata
        if let Some(ref kv) = self.key_value_metadata {
            write_field_begin(w, T_LIST, 5, last_id)?;
            write_list_begin(w, T_STRUCT, kv.len())?;
            for k in kv {
                k.write_to(w)?;
            }
            last_id = 5;
        }

        // 6: created_by
        if let Some(ref cb) = self.created_by {
            write_field_begin(w, T_BINARY, 6, last_id)?;
            write_string(w, cb)?;
            // last_id = 6; // Last field
        }

        w.write_all(&[T_STOP])
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PageType {
    DataPage = 0,
    IndexPage = 1,
    DictionaryPage = 2,
    DataPageV2 = 3,
}

pub struct PageHeader {
    pub type_: PageType,
    pub uncompressed_page_size: i32,
    pub compressed_page_size: i32,
    pub crc: Option<i32>,
    pub data_page_header: Option<DataPageHeader>,
    pub dictionary_page_header: Option<DictionaryPageHeader>,
    // data_page_header_v2
}

impl TSerializable for PageHeader {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: type
        write_field_begin(w, T_I32, 1, last_id)?;
        write_i32(w, self.type_ as i32)?;
        last_id = 1;

        // 2: uncompressed_page_size
        write_field_begin(w, T_I32, 2, last_id)?;
        write_i32(w, self.uncompressed_page_size)?;
        last_id = 2;

        // 3: compressed_page_size
        write_field_begin(w, T_I32, 3, last_id)?;
        write_i32(w, self.compressed_page_size)?;
        last_id = 3;

        // 4: crc
        if let Some(crc) = self.crc {
            write_field_begin(w, T_I32, 4, last_id)?;
            write_i32(w, crc)?;
            last_id = 4;
        }

        // 5: data_page_header
        if let Some(ref dph) = self.data_page_header {
            write_field_begin(w, T_STRUCT, 5, last_id)?;
            dph.write_to(w)?;
            last_id = 5;
        }

        // 7: dictionary_page_header
        if let Some(ref dph) = self.dictionary_page_header {
            write_field_begin(w, T_STRUCT, 7, last_id)?;
            dph.write_to(w)?;
            // last_id = 7; // Last field
        }

        w.write_all(&[T_STOP])
    }
}

pub struct DataPageHeader {
    pub num_values: i32,
    pub encoding: Encoding,
    pub definition_level_encoding: Encoding,
    pub repetition_level_encoding: Encoding,
    pub statistics: Option<Statistics>,
}

impl TSerializable for DataPageHeader {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: num_values
        write_field_begin(w, T_I32, 1, last_id)?;
        write_i32(w, self.num_values)?;
        last_id = 1;

        // 2: encoding
        write_field_begin(w, T_I32, 2, last_id)?;
        write_i32(w, self.encoding as i32)?;
        last_id = 2;

        // 3: definition_level_encoding
        write_field_begin(w, T_I32, 3, last_id)?;
        write_i32(w, self.definition_level_encoding as i32)?;
        last_id = 3;

        // 4: repetition_level_encoding
        write_field_begin(w, T_I32, 4, last_id)?;
        write_i32(w, self.repetition_level_encoding as i32)?;
        last_id = 4;

        w.write_all(&[T_STOP])
    }
}

pub struct DictionaryPageHeader {
    pub num_values: i32,
    pub encoding: Encoding,
    pub is_sorted: Option<bool>,
}

impl TSerializable for DictionaryPageHeader {
    fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let mut last_id = 0;

        // 1: num_values
        write_field_begin(w, T_I32, 1, last_id)?;
        write_i32(w, self.num_values)?;
        last_id = 1;

        // 2: encoding
        write_field_begin(w, T_I32, 2, last_id)?;
        write_i32(w, self.encoding as i32)?;
        last_id = 2;

        // 3: is_sorted
        // 3: is_sorted
        if let Some(s) = self.is_sorted {
            write_bool_field(w, s, 3, last_id)?;
            // last_id = 3;
        }
        w.write_all(&[T_STOP])
    }
}

pub struct Statistics {
    pub max: Option<Vec<u8>>,
    pub min: Option<Vec<u8>>,
    pub null_count: Option<i64>,
    pub distinct_count: Option<i64>,
}
