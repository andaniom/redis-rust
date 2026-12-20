use crate::models::{
    CustomFormatter, DecodeRequest, DecodeResponse, DecodeStep, DecoderKind, ProtobufProfile,
};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use prost_reflect::{DescriptorPool, DynamicMessage, ReflectMessage, Value as ProstValue};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_DECOMPRESS_BYTES: usize = 64 * 1024 * 1024; // 64 MiB zip-bomb guard
const OVERSIZE_PREVIEW_BYTES: usize = 2048;

pub fn detect_decoder_kind(raw: &[u8]) -> DecoderKind {
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        return DecoderKind::Gzip;
    }
    if raw.len() >= 2 && raw[0] == 0x78 && matches!(raw[1], 0x01 | 0x5e | 0x9c | 0xda) {
        return DecoderKind::Deflate;
    }
    if raw.len() >= 2 && raw[0] == 0xac && raw[1] == 0xed {
        return DecoderKind::JavaSerialize;
    }
    if raw.len() >= 2 && raw[0] == 0x80 && raw[1] <= 5 {
        return DecoderKind::Pickle;
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        let t = s.trim_start();
        if (t.starts_with('{') || t.starts_with('['))
            && serde_json::from_str::<serde_json::Value>(t).is_ok()
        {
            return DecoderKind::Json;
        }
        if t.starts_with("a:")
            || t.starts_with("O:")
            || t.starts_with("s:")
            || t.starts_with("i:")
            || t.starts_with("d:")
            || t.starts_with("b:")
            || t == "N;"
        {
            return DecoderKind::PhpSerialize;
        }
        return DecoderKind::Text;
    }
    DecoderKind::Hex
}

pub fn decode_payload(
    req: &DecodeRequest,
    custom_formatters: &[CustomFormatter],
    protobuf_profiles: &[ProtobufProfile],
    over_size_mb: usize,
) -> DecodeResponse {
    let raw = match B64.decode(req.raw_b64.trim()) {
        Ok(bytes) => bytes,
        Err(err) => {
            return DecodeResponse {
                steps: vec![DecodeStep {
                    label: "Base64 Input".to_string(),
                    meta: "invalid base64".to_string(),
                    active: true,
                }],
                output_text: String::new(),
                output_format: "text".to_string(),
                detected_kind: DecoderKind::Text,
                byte_len: 0,
                oversize: false,
                error: Some(format!("Failed to decode base64 payload: {err}")),
            };
        }
    };

    let limit_bytes = over_size_mb.saturating_mul(1024 * 1024);
    if req.decoder == DecoderKind::Auto && limit_bytes > 0 && raw.len() > limit_bytes {
        let preview_slice = &raw[..raw.len().min(OVERSIZE_PREVIEW_BYTES)];
        let is_bin = is_likely_binary(preview_slice);
        let preview = if is_bin {
            format_hex_dump(preview_slice)
        } else {
            String::from_utf8_lossy(preview_slice).into_owned()
        };
        return DecodeResponse {
            steps: vec![DecodeStep {
                label: "Raw Bytes".to_string(),
                meta: format!("{} B (oversize > {} MB)", raw.len(), over_size_mb),
                active: true,
            }],
            output_text: format!(
                "[Oversize payload: {} bytes exceeds {} MB auto-decode limit. Select an explicit decoder to force full inspection.]\n\n{}",
                raw.len(),
                over_size_mb,
                preview
            ),
            output_format: if is_bin { "hex" } else { "text" }.to_string(),
            detected_kind: if is_bin {
                DecoderKind::Hex
            } else {
                DecoderKind::Text
            },
            byte_len: raw.len(),
            oversize: true,
            error: None,
        };
    }

    match req.decoder {
        DecoderKind::Auto => decode_auto(&raw),
        DecoderKind::Text => decode_text(&raw),
        DecoderKind::Json => decode_json(&raw),
        DecoderKind::Hex => decode_hex(&raw),
        DecoderKind::Binary => decode_binary(&raw),
        DecoderKind::Gzip => decode_gzip(&raw),
        DecoderKind::Deflate => decode_deflate(&raw),
        DecoderKind::DeflateRaw => decode_deflate_raw(&raw),
        DecoderKind::Brotli => decode_brotli(&raw),
        DecoderKind::Msgpack => decode_msgpack(&raw),
        DecoderKind::Protobuf => decode_protobuf(
            &raw,
            req.protobuf_profile_id.as_deref(),
            req.protobuf_message_type.as_deref(),
            protobuf_profiles,
        ),
        DecoderKind::PhpSerialize => decode_php_serialize(&raw),
        DecoderKind::JavaSerialize => decode_java_serialize(&raw),
        DecoderKind::Pickle => decode_pickle(&raw),
        DecoderKind::Custom => decode_custom(
            &raw,
            req.custom_formatter_id.as_deref(),
            custom_formatters,
        ),
    }
}

pub fn is_likely_binary(raw: &[u8]) -> bool {
    !is_printable_utf8(raw)
}

pub fn detect_payload_decoder(raw: &[u8]) -> DecoderKind {
    decode_auto(raw).detected_kind
}

fn is_printable_utf8(raw: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(raw) else {
        return false;
    };
    !s.chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

fn is_valid_json_container(raw: &[u8]) -> Option<serde_json::Value> {
    let s = std::str::from_utf8(raw).ok()?.trim();
    if !(s.starts_with('{') || s.starts_with('[')) {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(s).ok()
}

fn decode_auto(raw: &[u8]) -> DecodeResponse {
    if raw.is_empty() {
        return DecodeResponse {
            steps: vec![DecodeStep {
                label: "Raw Bytes".to_string(),
                meta: "0 B".to_string(),
                active: true,
            }],
            output_text: String::new(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Text,
            byte_len: 0,
            oversize: false,
            error: None,
        };
    }

    // 1. Gzip (0x1f 0x8b)
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        if let Ok(decompressed) = decompress_gzip(raw) {
            return finalize_decompressed(
                raw.len(),
                "Gzip Decompress",
                DecoderKind::Gzip,
                &decompressed,
            );
        }
    }

    // 2. Zlib/Deflate (0x78 with valid RFC1950 header check)
    if raw.len() >= 2
        && raw[0] == 0x78
        && ((raw[0] as u16) * 256 + (raw[1] as u16)).is_multiple_of(31)
    {
        if let Ok(decompressed) = decompress_zlib(raw) {
            return finalize_decompressed(
                raw.len(),
                "Deflate Decompress",
                DecoderKind::Deflate,
                &decompressed,
            );
        }
    }

    // 3. Java Serialization (0xAC 0xED 0x00 0x05)
    if raw.len() >= 4 && raw[0] == 0xac && raw[1] == 0xed && raw[2] == 0x00 && raw[3] == 0x05 {
        if let Ok(val) = parse_java_serialize(raw) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return DecodeResponse {
                    steps: vec![
                        DecodeStep {
                            label: "Raw Bytes".to_string(),
                            meta: format!("{} B", raw.len()),
                            active: false,
                        },
                        DecodeStep {
                            label: "Java Serialize".to_string(),
                            meta: "AC ED 00 05".to_string(),
                            active: true,
                        },
                    ],
                    output_text: pretty,
                    output_format: "json".to_string(),
                    detected_kind: DecoderKind::JavaSerialize,
                    byte_len: raw.len(),
                    oversize: false,
                    error: None,
                };
            }
        }
    }

    // 4. Python Pickle binary protocol (0x80 <proto 2..=5> ... '.')
    if raw.len() >= 3 && raw[0] == 0x80 && (1..=5).contains(&raw[1]) && raw.last() == Some(&b'.') {
        if let Ok(val) = parse_pickle(raw) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return DecodeResponse {
                    steps: vec![
                        DecodeStep {
                            label: "Raw Bytes".to_string(),
                            meta: format!("{} B", raw.len()),
                            active: false,
                        },
                        DecodeStep {
                            label: "Python Pickle".to_string(),
                            meta: format!("protocol {}", raw[1]),
                            active: true,
                        },
                    ],
                    output_text: pretty,
                    output_format: "json".to_string(),
                    detected_kind: DecoderKind::Pickle,
                    byte_len: raw.len(),
                    oversize: false,
                    error: None,
                };
            }
        }
    }

    // 5. JSON ({...} or [...])
    if let Some(val) = is_valid_json_container(raw) {
        if let Ok(pretty) = serde_json::to_string_pretty(&val) {
            return DecodeResponse {
                steps: vec![
                    DecodeStep {
                        label: "Raw Bytes".to_string(),
                        meta: format!("{} B", raw.len()),
                        active: false,
                    },
                    DecodeStep {
                        label: "JSON Format".to_string(),
                        meta: "pretty-printed".to_string(),
                        active: true,
                    },
                ],
                output_text: pretty,
                output_format: "json".to_string(),
                detected_kind: DecoderKind::Json,
                byte_len: raw.len(),
                oversize: false,
                error: None,
            };
        }
    }

    // 6. PHP Serialize (a:, O:, s:, i:, d:, b:, N;, C:)
    if looks_like_php_serialize(raw) {
        if let Ok(val) = parse_php_serialize(raw) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return DecodeResponse {
                    steps: vec![
                        DecodeStep {
                            label: "Raw Bytes".to_string(),
                            meta: format!("{} B", raw.len()),
                            active: false,
                        },
                        DecodeStep {
                            label: "PHP Serialize".to_string(),
                            meta: "structured JSON".to_string(),
                            active: true,
                        },
                    ],
                    output_text: pretty,
                    output_format: "json".to_string(),
                    detected_kind: DecoderKind::PhpSerialize,
                    byte_len: raw.len(),
                    oversize: false,
                    error: None,
                };
            }
        }
    }

    // 7. Msgpack (only if non-printable UTF-8, and consumes entire buffer cleanly)
    if !is_printable_utf8(raw) && looks_like_msgpack_start(raw[0]) {
        if let Ok(val) = parse_msgpack_exact(raw) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return DecodeResponse {
                    steps: vec![
                        DecodeStep {
                            label: "Raw Bytes".to_string(),
                            meta: format!("{} B", raw.len()),
                            active: false,
                        },
                        DecodeStep {
                            label: "Msgpack".to_string(),
                            meta: "decoded to JSON".to_string(),
                            active: true,
                        },
                    ],
                    output_text: pretty,
                    output_format: "json".to_string(),
                    detected_kind: DecoderKind::Msgpack,
                    byte_len: raw.len(),
                    oversize: false,
                    error: None,
                };
            }
        }
    }

    // 8. Speculative Brotli (only if non-printable UTF-8 and output is valid JSON or printable UTF-8)
    if !is_printable_utf8(raw) {
        if let Ok(decompressed) = decompress_brotli(raw) {
            if !decompressed.is_empty()
                && (is_valid_json_container(&decompressed).is_some()
                    || is_printable_utf8(&decompressed))
            {
                return finalize_decompressed(
                    raw.len(),
                    "Brotli Decompress",
                    DecoderKind::Brotli,
                    &decompressed,
                );
            }
        }
    }

    // 9. UTF-8 Text vs Hex fallback
    if is_printable_utf8(raw) {
        decode_text(raw)
    } else {
        decode_hex(raw)
    }
}

fn finalize_decompressed(
    raw_len: usize,
    decompress_label: &str,
    outer_kind: DecoderKind,
    decompressed: &[u8],
) -> DecodeResponse {
    let mut steps = vec![
        DecodeStep {
            label: "Raw Bytes".to_string(),
            meta: format!("{raw_len} B"),
            active: false,
        },
        DecodeStep {
            label: decompress_label.to_string(),
            meta: format!("{raw_len} B -> {} B", decompressed.len()),
            active: true,
        },
    ];

    if let Some(json_val) = is_valid_json_container(decompressed) {
        if let Ok(pretty) = serde_json::to_string_pretty(&json_val) {
            steps.push(DecodeStep {
                label: "JSON Format".to_string(),
                meta: "pretty-printed".to_string(),
                active: true,
            });
            return DecodeResponse {
                steps,
                output_text: pretty,
                output_format: "json".to_string(),
                detected_kind: outer_kind,
                byte_len: raw_len,
                oversize: false,
                error: None,
            };
        }
    }

    if is_printable_utf8(decompressed) {
        let text = String::from_utf8_lossy(decompressed).into_owned();
        steps.push(DecodeStep {
            label: "UTF-8 Text".to_string(),
            meta: format!("{} chars", text.chars().count()),
            active: true,
        });
        DecodeResponse {
            steps,
            output_text: text,
            output_format: "text".to_string(),
            detected_kind: outer_kind,
            byte_len: raw_len,
            oversize: false,
            error: None,
        }
    } else {
        steps.push(DecodeStep {
            label: "Hex Dump".to_string(),
            meta: format!("{} B binary", decompressed.len()),
            active: true,
        });
        DecodeResponse {
            steps,
            output_text: format_hex_dump(decompressed),
            output_format: "hex".to_string(),
            detected_kind: outer_kind,
            byte_len: raw_len,
            oversize: false,
            error: None,
        }
    }
}

fn decode_text(raw: &[u8]) -> DecodeResponse {
    match std::str::from_utf8(raw) {
        Ok(s) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "UTF-8 Text".to_string(),
                meta: format!("{} B", raw.len()),
                active: true,
            }],
            output_text: s.to_string(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Text,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(_) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "UTF-8 Text (Lossy)".to_string(),
                meta: format!("{} B", raw.len()),
                active: true,
            }],
            output_text: String::from_utf8_lossy(raw).into_owned(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Text,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
    }
}

fn decode_json(raw: &[u8]) -> DecodeResponse {
    match serde_json::from_slice::<serde_json::Value>(raw) {
        Ok(val) => {
            let pretty = serde_json::to_string_pretty(&val).unwrap_or_default();
            DecodeResponse {
                steps: vec![
                    DecodeStep {
                        label: "Raw Bytes".to_string(),
                        meta: format!("{} B", raw.len()),
                        active: false,
                    },
                    DecodeStep {
                        label: "JSON Format".to_string(),
                        meta: "pretty-printed".to_string(),
                        active: true,
                    },
                ],
                output_text: pretty,
                output_format: "json".to_string(),
                detected_kind: DecoderKind::Json,
                byte_len: raw.len(),
                oversize: false,
                error: None,
            }
        }
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "JSON Format".to_string(),
                meta: "parse error".to_string(),
                active: true,
            }],
            output_text: String::from_utf8_lossy(raw).into_owned(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Json,
            byte_len: raw.len(),
            oversize: false,
            error: Some(format!("Invalid JSON: {err}")),
        },
    }
}

fn decode_hex(raw: &[u8]) -> DecodeResponse {
    DecodeResponse {
        steps: vec![DecodeStep {
            label: "Hex Dump".to_string(),
            meta: format!("{} B", raw.len()),
            active: true,
        }],
        output_text: format_hex_dump(raw),
        output_format: "hex".to_string(),
        detected_kind: DecoderKind::Hex,
        byte_len: raw.len(),
        oversize: false,
        error: None,
    }
}

fn decode_binary(raw: &[u8]) -> DecodeResponse {
    DecodeResponse {
        steps: vec![DecodeStep {
            label: "Binary (8-bit)".to_string(),
            meta: format!("{} B ({} bits)", raw.len(), raw.len() * 8),
            active: true,
        }],
        output_text: format_binary_dump(raw),
        output_format: "binary".to_string(),
        detected_kind: DecoderKind::Binary,
        byte_len: raw.len(),
        oversize: false,
        error: None,
    }
}

pub fn format_hex_dump(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for (line_idx, chunk) in raw.chunks(16).enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let offset = line_idx * 16;
        out.push_str(&format!("{offset:08x}  "));
        for i in 0..16 {
            if i == 8 {
                out.push(' ');
            }
            if let Some(b) = chunk.get(i) {
                out.push_str(&format!("{b:02x} "));
            } else {
                out.push_str("   ");
            }
        }
        out.push_str(" |");
        for &b in chunk {
            if (0x20..=0x7e).contains(&b) {
                out.push(b as char);
            } else {
                out.push('.');
            }
        }
        out.push('|');
    }
    out
}

pub fn format_binary_dump(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for (line_idx, chunk) in raw.chunks(8).enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let offset = line_idx * 8;
        out.push_str(&format!("{offset:08x}  "));
        for (i, &b) in chunk.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(&format!("{b:08b}"));
        }
    }
    out
}

fn read_capped<R: Read>(reader: R) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut limited = reader.take((MAX_DECOMPRESS_BYTES + 1) as u64);
    limited.read_to_end(&mut buf)?;
    if buf.len() > MAX_DECOMPRESS_BYTES {
        bail!("Decompressed output exceeds {MAX_DECOMPRESS_BYTES} byte limit");
    }
    Ok(buf)
}

fn decompress_gzip(raw: &[u8]) -> Result<Vec<u8>> {
    read_capped(GzDecoder::new(raw))
}

fn decompress_zlib(raw: &[u8]) -> Result<Vec<u8>> {
    read_capped(ZlibDecoder::new(raw))
}

fn decompress_deflate_raw(raw: &[u8]) -> Result<Vec<u8>> {
    read_capped(DeflateDecoder::new(raw))
}

fn decompress_brotli(raw: &[u8]) -> Result<Vec<u8>> {
    read_capped(brotli::Decompressor::new(raw, 4096))
}

fn decode_compression_error(raw: &[u8], kind: DecoderKind, label: &str, err: anyhow::Error) -> DecodeResponse {
    DecodeResponse {
        steps: vec![DecodeStep {
            label: label.to_string(),
            meta: "decompression failed".to_string(),
            active: true,
        }],
        output_text: format_hex_dump(raw),
        output_format: "hex".to_string(),
        detected_kind: kind,
        byte_len: raw.len(),
        oversize: false,
        error: Some(format!("{label} error: {err}")),
    }
}

fn decode_gzip(raw: &[u8]) -> DecodeResponse {
    match decompress_gzip(raw) {
        Ok(out) => finalize_decompressed(raw.len(), "Gzip Decompress", DecoderKind::Gzip, &out),
        Err(err) => decode_compression_error(raw, DecoderKind::Gzip, "Gzip Decompress", err),
    }
}

fn decode_deflate(raw: &[u8]) -> DecodeResponse {
    match decompress_zlib(raw) {
        Ok(out) => {
            finalize_decompressed(raw.len(), "Deflate Decompress", DecoderKind::Deflate, &out)
        }
        Err(err) => {
            decode_compression_error(raw, DecoderKind::Deflate, "Deflate Decompress", err)
        }
    }
}

fn decode_deflate_raw(raw: &[u8]) -> DecodeResponse {
    match decompress_deflate_raw(raw) {
        Ok(out) => finalize_decompressed(
            raw.len(),
            "DeflateRaw Decompress",
            DecoderKind::DeflateRaw,
            &out,
        ),
        Err(err) => decode_compression_error(
            raw,
            DecoderKind::DeflateRaw,
            "DeflateRaw Decompress",
            err,
        ),
    }
}

fn decode_brotli(raw: &[u8]) -> DecodeResponse {
    match decompress_brotli(raw) {
        Ok(out) => {
            finalize_decompressed(raw.len(), "Brotli Decompress", DecoderKind::Brotli, &out)
        }
        Err(err) => decode_compression_error(raw, DecoderKind::Brotli, "Brotli Decompress", err),
    }
}

// ---------------------------------------------------------------------------
// Msgpack
// ---------------------------------------------------------------------------

fn looks_like_msgpack_start(first: u8) -> bool {
    matches!(
        first,
        0x80..=0x9f
            | 0xa0..=0xbf
            | 0xc0
            | 0xc2..=0xdf
    )
}

fn parse_msgpack_exact(raw: &[u8]) -> Result<serde_json::Value> {
    let mut cursor = std::io::Cursor::new(raw);
    let val = rmpv::decode::read_value(&mut cursor)
        .map_err(|e| anyhow!("Msgpack decode failed: {e}"))?;
    if (cursor.position() as usize) != raw.len() {
        bail!("Trailing bytes after msgpack value");
    }
    Ok(rmpv_to_json(&val))
}

fn parse_msgpack_all(raw: &[u8]) -> Result<serde_json::Value> {
    let mut cursor = std::io::Cursor::new(raw);
    let mut values = Vec::new();
    while (cursor.position() as usize) < raw.len() {
        let val = rmpv::decode::read_value(&mut cursor)
            .map_err(|e| anyhow!("Msgpack decode failed: {e}"))?;
        values.push(rmpv_to_json(&val));
    }
    match values.len() {
        0 => Ok(serde_json::Value::Null),
        1 => Ok(values.into_iter().next().unwrap_or(serde_json::Value::Null)),
        _ => Ok(serde_json::Value::Array(values)),
    }
}

fn rmpv_to_json(val: &rmpv::Value) -> serde_json::Value {
    match val {
        rmpv::Value::Nil => serde_json::Value::Null,
        rmpv::Value::Boolean(b) => serde_json::Value::Bool(*b),
        rmpv::Value::Integer(int) => {
            if let Some(i) = int.as_i64() {
                serde_json::Value::Number(i.into())
            } else if let Some(u) = int.as_u64() {
                serde_json::Value::Number(u.into())
            } else {
                serde_json::Value::String(int.to_string())
            }
        }
        rmpv::Value::F32(f) => serde_json::Number::from_f64(*f as f64)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
        rmpv::Value::F64(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
        rmpv::Value::String(s) => match s.as_str() {
            Some(text) => serde_json::Value::String(text.to_string()),
            None => serde_json::Value::String(format!("base64:{}", B64.encode(s.as_bytes()))),
        },
        rmpv::Value::Binary(bytes) => {
            if is_printable_utf8(bytes) {
                serde_json::Value::String(String::from_utf8_lossy(bytes).into_owned())
            } else {
                serde_json::Value::String(format!("base64:{}", B64.encode(bytes)))
            }
        }
        rmpv::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(rmpv_to_json).collect())
        }
        rmpv::Value::Map(entries) => {
            let mut map = serde_json::Map::new();
            for (k, v) in entries {
                let key_str = match rmpv_to_json(k) {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                map.insert(key_str, rmpv_to_json(v));
            }
            serde_json::Value::Object(map)
        }
        rmpv::Value::Ext(ext_type, data) => serde_json::json!({
            "$ext_type": ext_type,
            "data_b64": B64.encode(data),
        }),
    }
}

fn decode_msgpack(raw: &[u8]) -> DecodeResponse {
    match parse_msgpack_all(raw) {
        Ok(val) => DecodeResponse {
            steps: vec![
                DecodeStep {
                    label: "Raw Bytes".to_string(),
                    meta: format!("{} B", raw.len()),
                    active: false,
                },
                DecodeStep {
                    label: "Msgpack".to_string(),
                    meta: "rmpv -> JSON".to_string(),
                    active: true,
                },
            ],
            output_text: serde_json::to_string_pretty(&val).unwrap_or_default(),
            output_format: "json".to_string(),
            detected_kind: DecoderKind::Msgpack,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "Msgpack".to_string(),
                meta: "decode failed".to_string(),
                active: true,
            }],
            output_text: format_hex_dump(raw),
            output_format: "hex".to_string(),
            detected_kind: DecoderKind::Msgpack,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------
// Protobuf (schema + raw wire fallback)
// ---------------------------------------------------------------------------

fn decode_protobuf(
    raw: &[u8],
    profile_id: Option<&str>,
    message_type: Option<&str>,
    profiles: &[ProtobufProfile],
) -> DecodeResponse {
    if let Some(pid) = profile_id.filter(|s| !s.trim().is_empty()) {
        if let Some(profile) = profiles.iter().find(|p| p.id == pid) {
            match decode_protobuf_with_profile(raw, profile, message_type) {
                Ok((msg_name, json_val)) => {
                    return DecodeResponse {
                        steps: vec![
                            DecodeStep {
                                label: "Raw Bytes".to_string(),
                                meta: format!("{} B", raw.len()),
                                active: false,
                            },
                            DecodeStep {
                                label: "Protobuf Schema".to_string(),
                                meta: format!("{} ({})", profile.name, msg_name),
                                active: true,
                            },
                        ],
                        output_text: serde_json::to_string_pretty(&json_val).unwrap_or_default(),
                        output_format: "json".to_string(),
                        detected_kind: DecoderKind::Protobuf,
                        byte_len: raw.len(),
                        oversize: false,
                        error: None,
                    };
                }
                Err(err) => {
                    // Fallback to wire decoder while reporting schema error
                    let wire = decode_protobuf_wire(raw);
                    return DecodeResponse {
                        steps: vec![
                            DecodeStep {
                                label: "Protobuf Schema".to_string(),
                                meta: "schema decode failed".to_string(),
                                active: false,
                            },
                            DecodeStep {
                                label: "Protobuf Raw Wire".to_string(),
                                meta: "fallback".to_string(),
                                active: true,
                            },
                        ],
                        output_text: wire.output_text,
                        output_format: wire.output_format,
                        detected_kind: DecoderKind::Protobuf,
                        byte_len: raw.len(),
                        oversize: false,
                        error: Some(format!("Schema decode failed ({err}); showing raw wire")),
                    };
                }
            }
        } else {
            return DecodeResponse {
                steps: vec![DecodeStep {
                    label: "Protobuf Schema".to_string(),
                    meta: "profile not found".to_string(),
                    active: true,
                }],
                output_text: decode_protobuf_wire(raw).output_text,
                output_format: "json".to_string(),
                detected_kind: DecoderKind::Protobuf,
                byte_len: raw.len(),
                oversize: false,
                error: Some(format!("Protobuf profile '{pid}' not found")),
            };
        }
    }

    decode_protobuf_wire(raw)
}

fn decode_protobuf_with_profile(
    raw: &[u8],
    profile: &ProtobufProfile,
    message_type: Option<&str>,
) -> Result<(String, serde_json::Value)> {
    if profile.proto_paths.is_empty() {
        bail!("Protobuf profile '{}' has no .proto paths", profile.name);
    }
    let mut include_dirs: Vec<PathBuf> = profile
        .proto_paths
        .iter()
        .filter_map(|p| PathBuf::from(p).parent().map(|d| d.to_path_buf()))
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    if include_dirs.is_empty() {
        include_dirs.push(PathBuf::from("."));
    }
    include_dirs.sort();
    include_dirs.dedup();

    let fds = protox::compile(&profile.proto_paths, &include_dirs)
        .map_err(|e| anyhow!("protox compile error: {e}"))?;
    let pool = DescriptorPool::from_file_descriptor_set(fds)
        .map_err(|e| anyhow!("DescriptorPool error: {e}"))?;

    let target_name = message_type
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| profile.message_types.first().cloned())
        .ok_or_else(|| anyhow!("No protobuf message type selected"))?;

    let desc = pool
        .get_message_by_name(&target_name)
        .ok_or_else(|| anyhow!("Message type '{target_name}' not found in proto descriptors"))?;

    let msg = DynamicMessage::decode(desc, raw)
        .map_err(|e| anyhow!("Protobuf decode error: {e}"))?;
    Ok((target_name, dynamic_message_to_json(&msg)))
}

fn dynamic_message_to_json(msg: &DynamicMessage) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for field_desc in msg.descriptor().fields() {
        if !msg.has_field(&field_desc) {
            continue;
        }
        let val = msg.get_field(&field_desc);
        map.insert(
            field_desc.name().to_string(),
            prost_value_to_json(val.as_ref(), &field_desc),
        );
    }
    serde_json::Value::Object(map)
}

fn prost_value_to_json(
    val: &ProstValue,
    field_desc: &prost_reflect::FieldDescriptor,
) -> serde_json::Value {
    match val {
        ProstValue::Bool(b) => serde_json::Value::Bool(*b),
        ProstValue::I32(i) => serde_json::Value::Number((*i).into()),
        ProstValue::I64(i) => serde_json::Value::Number((*i).into()),
        ProstValue::U32(u) => serde_json::Value::Number((*u).into()),
        ProstValue::U64(u) => serde_json::Value::Number((*u).into()),
        ProstValue::F32(f) => serde_json::Number::from_f64(*f as f64)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
        ProstValue::F64(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
        ProstValue::String(s) => serde_json::Value::String(s.clone()),
        ProstValue::Bytes(b) => serde_json::Value::String(B64.encode(b)),
        ProstValue::EnumNumber(num) => {
            if let prost_reflect::Kind::Enum(enum_desc) = field_desc.kind() {
                if let Some(ev) = enum_desc.get_value(*num) {
                    return serde_json::Value::String(ev.name().to_string());
                }
            }
            serde_json::Value::Number((*num).into())
        }
        ProstValue::Message(sub) => dynamic_message_to_json(sub),
        ProstValue::List(items) => serde_json::Value::Array(
            items
                .iter()
                .map(|item| prost_value_to_json(item, field_desc))
                .collect(),
        ),
        ProstValue::Map(map) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in map {
                let key_str = match k {
                    prost_reflect::MapKey::Bool(b) => b.to_string(),
                    prost_reflect::MapKey::I32(i) => i.to_string(),
                    prost_reflect::MapKey::I64(i) => i.to_string(),
                    prost_reflect::MapKey::U32(u) => u.to_string(),
                    prost_reflect::MapKey::U64(u) => u.to_string(),
                    prost_reflect::MapKey::String(s) => s.clone(),
                };
                obj.insert(key_str, prost_value_to_json(v, field_desc));
            }
            serde_json::Value::Object(obj)
        }
    }
}

fn decode_protobuf_wire(raw: &[u8]) -> DecodeResponse {
    match parse_wire_message(raw, 0) {
        Ok(val) => DecodeResponse {
            steps: vec![
                DecodeStep {
                    label: "Raw Bytes".to_string(),
                    meta: format!("{} B", raw.len()),
                    active: false,
                },
                DecodeStep {
                    label: "Protobuf Raw Wire".to_string(),
                    meta: "schemaless wire decoder".to_string(),
                    active: true,
                },
            ],
            output_text: serde_json::to_string_pretty(&val).unwrap_or_default(),
            output_format: "json".to_string(),
            detected_kind: DecoderKind::Protobuf,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "Protobuf Raw Wire".to_string(),
                meta: "wire parse failed".to_string(),
                active: true,
            }],
            output_text: format_hex_dump(raw),
            output_format: "hex".to_string(),
            detected_kind: DecoderKind::Protobuf,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}

fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        if *pos >= bytes.len() {
            bail!("Unexpected EOF while reading protobuf varint");
        }
        let b = bytes[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
    bail!("Protobuf varint overflow");
}

fn parse_wire_message(bytes: &[u8], depth: usize) -> Result<serde_json::Value> {
    if depth > 16 {
        bail!("Protobuf nesting too deep");
    }
    let mut pos = 0usize;
    let mut map: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    let mut field_count = 0usize;

    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = (tag & 0x07) as u8;
        if field_num == 0 || field_num > 536_870_911 {
            bail!("Invalid protobuf field number {field_num}");
        }
        field_count += 1;

        let val = match wire_type {
            0 => {
                let v = read_varint(bytes, &mut pos)?;
                serde_json::Value::Number(v.into())
            }
            1 => {
                if pos + 8 > bytes.len() {
                    bail!("Truncated 64-bit protobuf field");
                }
                let slice: [u8; 8] = bytes[pos..pos + 8].try_into()?;
                pos += 8;
                let u = u64::from_le_bytes(slice);
                serde_json::json!({
                    "fixed64": u,
                    "double": f64::from_le_bytes(slice),
                })
            }
            2 => {
                let len = read_varint(bytes, &mut pos)? as usize;
                if pos.saturating_add(len) > bytes.len() {
                    bail!("Truncated length-delimited protobuf field");
                }
                let sub = &bytes[pos..pos + len];
                pos += len;
                if sub.is_empty() {
                    serde_json::Value::String(String::new())
                } else if is_printable_utf8(sub) {
                    serde_json::Value::String(String::from_utf8_lossy(sub).into_owned())
                } else if let Ok(nested) = parse_wire_message(sub, depth + 1) {
                    nested
                } else {
                    serde_json::json!({
                        "hex": sub.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
                        "base64": B64.encode(sub),
                    })
                }
            }
            5 => {
                if pos + 4 > bytes.len() {
                    bail!("Truncated 32-bit protobuf field");
                }
                let slice: [u8; 4] = bytes[pos..pos + 4].try_into()?;
                pos += 4;
                let u = u32::from_le_bytes(slice);
                serde_json::json!({
                    "fixed32": u,
                    "float": f32::from_le_bytes(slice),
                })
            }
            other => bail!("Unsupported protobuf wire type {other}"),
        };

        let key = field_num.to_string();
        match map.get_mut(&key) {
            Some(existing) => {
                if let serde_json::Value::Array(arr) = existing {
                    arr.push(val);
                } else {
                    let prev = existing.take();
                    *existing = serde_json::Value::Array(vec![prev, val]);
                }
            }
            None => {
                map.insert(key, val);
            }
        }
    }

    if field_count == 0 && !bytes.is_empty() {
        bail!("Empty protobuf message");
    }

    Ok(serde_json::Value::Object(map))
}

// ---------------------------------------------------------------------------
// PHP Serialize
// ---------------------------------------------------------------------------

fn looks_like_php_serialize(raw: &[u8]) -> bool {
    raw.starts_with(b"N;")
        || raw.starts_with(b"b:")
        || raw.starts_with(b"i:")
        || raw.starts_with(b"d:")
        || raw.starts_with(b"s:")
        || raw.starts_with(b"a:")
        || raw.starts_with(b"O:")
        || raw.starts_with(b"C:")
}

struct PhpParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PhpParser<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn peek(&self) -> Result<u8> {
        self.bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| anyhow!("Unexpected EOF in PHP serialize stream"))
    }

    fn expect(&mut self, expected: u8) -> Result<()> {
        let b = self.peek()?;
        if b != expected {
            bail!(
                "Expected '{}' at byte {}, got '{}'",
                expected as char,
                self.pos,
                b as char
            );
        }
        self.pos += 1;
        Ok(())
    }

    fn read_until(&mut self, delim: u8) -> Result<&'a str> {
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != delim {
            self.pos += 1;
        }
        if self.pos >= self.bytes.len() {
            bail!("Missing delimiter '{}' in PHP serialize stream", delim as char);
        }
        let slice = &self.bytes[start..self.pos];
        self.pos += 1;
        std::str::from_utf8(slice).map_err(|e| anyhow!("Invalid UTF-8 token in PHP stream: {e}"))
    }

    fn read_php_string_bytes(&mut self) -> Result<&'a [u8]> {
        let len_str = self.read_until(b':')?;
        let len: usize = len_str
            .parse()
            .with_context(|| format!("Invalid PHP string length '{len_str}'"))?;
        self.expect(b'"')?;
        if self.pos.saturating_add(len) > self.bytes.len() {
            bail!("PHP string length {len} exceeds buffer");
        }
        let slice = &self.bytes[self.pos..self.pos + len];
        self.pos += len;
        self.expect(b'"')?;
        Ok(slice)
    }

    fn format_php_bytes(slice: &[u8]) -> String {
        match std::str::from_utf8(slice) {
            Ok(s) => s.replace('\0', "::").trim_start_matches("::").to_string(),
            Err(_) => format!("base64:{}", B64.encode(slice)),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<serde_json::Value> {
        if depth > 128 {
            bail!("PHP serialize recursion limit exceeded");
        }
        let tag = self.peek()?;
        self.pos += 1;

        match tag {
            b'N' => {
                self.expect(b';')?;
                Ok(serde_json::Value::Null)
            }
            b'b' => {
                self.expect(b':')?;
                let val_str = self.read_until(b';')?;
                match val_str {
                    "0" => Ok(serde_json::Value::Bool(false)),
                    "1" => Ok(serde_json::Value::Bool(true)),
                    _ => bail!("Invalid PHP bool '{val_str}'"),
                }
            }
            b'i' => {
                self.expect(b':')?;
                let num_str = self.read_until(b';')?;
                let n: i64 = num_str
                    .parse()
                    .with_context(|| format!("Invalid PHP integer '{num_str}'"))?;
                Ok(serde_json::Value::Number(n.into()))
            }
            b'd' => {
                self.expect(b':')?;
                let f_str = self.read_until(b';')?;
                if matches!(f_str, "INF" | "-INF" | "NAN") {
                    return Ok(serde_json::Value::String(f_str.to_string()));
                }
                let f: f64 = f_str
                    .parse()
                    .with_context(|| format!("Invalid PHP float '{f_str}'"))?;
                Ok(serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(f_str.to_string())))
            }
            b's' => {
                self.expect(b':')?;
                let slice = self.read_php_string_bytes()?;
                self.expect(b';')?;
                let s = match std::str::from_utf8(slice) {
                    Ok(v) => v.to_string(),
                    Err(_) => format!("base64:{}", B64.encode(slice)),
                };
                Ok(serde_json::Value::String(s))
            }
            b'a' => {
                self.expect(b':')?;
                let count_str = self.read_until(b':')?;
                let count: usize = count_str
                    .parse()
                    .with_context(|| format!("Invalid PHP array count '{count_str}'"))?;
                self.expect(b'{')?;
                let mut pairs = Vec::with_capacity(count);
                let mut sequential_list = true;
                for idx in 0..count {
                    let k = self.parse_value(depth + 1)?;
                    let v = self.parse_value(depth + 1)?;
                    if k.as_i64() != Some(idx as i64) {
                        sequential_list = false;
                    }
                    pairs.push((k, v));
                }
                self.expect(b'}')?;
                if sequential_list {
                    Ok(serde_json::Value::Array(
                        pairs.into_iter().map(|(_, v)| v).collect(),
                    ))
                } else {
                    let mut map = serde_json::Map::new();
                    for (k, v) in pairs {
                        let key_str = match k {
                            serde_json::Value::String(s) => s,
                            serde_json::Value::Number(n) => n.to_string(),
                            other => other.to_string(),
                        };
                        map.insert(key_str, v);
                    }
                    Ok(serde_json::Value::Object(map))
                }
            }
            b'O' => {
                self.expect(b':')?;
                let class_bytes = self.read_php_string_bytes()?;
                let class_name = String::from_utf8_lossy(class_bytes).into_owned();
                self.expect(b':')?;
                let count_str = self.read_until(b':')?;
                let count: usize = count_str
                    .parse()
                    .with_context(|| format!("Invalid PHP object property count '{count_str}'"))?;
                self.expect(b'{')?;
                let mut map = serde_json::Map::new();
                map.insert("__class".to_string(), serde_json::Value::String(class_name));
                for _ in 0..count {
                    let k = self.parse_php_key(depth + 1)?;
                    let v = self.parse_value(depth + 1)?;
                    map.insert(k, v);
                }
                self.expect(b'}')?;
                Ok(serde_json::Value::Object(map))
            }
            b'C' => {
                self.expect(b':')?;
                let class_bytes = self.read_php_string_bytes()?;
                let class_name = String::from_utf8_lossy(class_bytes).into_owned();
                self.expect(b':')?;
                let len_str = self.read_until(b':')?;
                let len: usize = len_str.parse()?;
                self.expect(b'{')?;
                if self.pos.saturating_add(len) > self.bytes.len() {
                    bail!("PHP custom object data exceeds buffer");
                }
                let data = &self.bytes[self.pos..self.pos + len];
                self.pos += len;
                self.expect(b'}')?;
                Ok(serde_json::json!({
                    "__class": class_name,
                    "__custom_data": String::from_utf8_lossy(data),
                }))
            }
            b'r' | b'R' => {
                self.expect(b':')?;
                let idx = self.read_until(b';')?;
                Ok(serde_json::json!({ "$ref": idx }))
            }
            other => bail!("Unsupported PHP serialize tag '{}'", other as char),
        }
    }

    fn parse_php_key(&mut self, depth: usize) -> Result<String> {
        if self.peek()? == b's' {
            self.pos += 1;
            self.expect(b':')?;
            let slice = self.read_php_string_bytes()?;
            self.expect(b';')?;
            return Ok(Self::format_php_bytes(slice));
        }
        let k = self.parse_value(depth)?;
        Ok(match k {
            serde_json::Value::String(s) => s,
            serde_json::Value::Number(n) => n.to_string(),
            other => other.to_string(),
        })
    }
}

pub fn parse_php_serialize(raw: &[u8]) -> Result<serde_json::Value> {
    let mut parser = PhpParser::new(raw);
    let val = parser.parse_value(0)?;
    // Allow trailing whitespace
    let rest = &raw[parser.pos..];
    if rest.iter().any(|b| !b.is_ascii_whitespace()) {
        bail!("Trailing bytes in PHP serialize stream");
    }
    Ok(val)
}

fn decode_php_serialize(raw: &[u8]) -> DecodeResponse {
    match parse_php_serialize(raw) {
        Ok(val) => DecodeResponse {
            steps: vec![
                DecodeStep {
                    label: "Raw Bytes".to_string(),
                    meta: format!("{} B", raw.len()),
                    active: false,
                },
                DecodeStep {
                    label: "PHP Serialize".to_string(),
                    meta: "structured JSON".to_string(),
                    active: true,
                },
            ],
            output_text: serde_json::to_string_pretty(&val).unwrap_or_default(),
            output_format: "json".to_string(),
            detected_kind: DecoderKind::PhpSerialize,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "PHP Serialize".to_string(),
                meta: "parse failed".to_string(),
                active: true,
            }],
            output_text: String::from_utf8_lossy(raw).into_owned(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::PhpSerialize,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------
// Java Object Serialization Stream (AC ED 00 05)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct JavaFieldDesc {
    type_code: u8,
    name: String,
    #[allow(dead_code)]
    class_name: Option<String>,
}

#[derive(Debug, Clone)]
struct JavaClassDesc {
    name: String,
    serial_version_uid: i64,
    flags: u8,
    fields: Vec<JavaFieldDesc>,
    super_class: Option<Box<JavaClassDesc>>,
}

struct JavaStreamParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    handles: Vec<serde_json::Value>,
    class_descs: HashMap<u32, JavaClassDesc>,
}

impl<'a> JavaStreamParser<'a> {
    const BASE_WIRE_HANDLE: u32 = 0x007E_0000;
    const SC_WRITE_METHOD: u8 = 0x01;
    const SC_SERIALIZABLE: u8 = 0x02;
    const SC_EXTERNALIZABLE: u8 = 0x04;
    const SC_BLOCK_DATA: u8 = 0x08;

    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            handles: Vec::new(),
            class_descs: HashMap::new(),
        }
    }

    fn read_u8(&mut self) -> Result<u8> {
        let b = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| anyhow!("Unexpected EOF in Java stream"))?;
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        if self.pos.saturating_add(len) > self.bytes.len() {
            bail!("Unexpected EOF reading {len} bytes in Java stream");
        }
        let s = &self.bytes[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn read_i16(&mut self) -> Result<i16> {
        Ok(self.read_u16()? as i16)
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        Ok(self.read_u32()? as i32)
    }

    fn read_u64(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_be_bytes(b.try_into()?))
    }

    fn read_i64(&mut self) -> Result<i64> {
        Ok(self.read_u64()? as i64)
    }

    fn read_utf(&mut self) -> Result<String> {
        let len = self.read_u16()? as usize;
        let b = self.read_bytes(len)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }

    fn read_long_utf(&mut self) -> Result<String> {
        let len = self.read_u64()? as usize;
        let b = self.read_bytes(len)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }

    fn alloc_handle(&mut self, placeholder: serde_json::Value) -> u32 {
        let handle = Self::BASE_WIRE_HANDLE + self.handles.len() as u32;
        self.handles.push(placeholder);
        handle
    }

    fn set_handle(&mut self, handle: u32, val: serde_json::Value) {
        let idx = handle.saturating_sub(Self::BASE_WIRE_HANDLE) as usize;
        if idx < self.handles.len() {
            self.handles[idx] = val;
        }
    }

    fn get_handle(&self, handle: u32) -> serde_json::Value {
        let idx = handle.saturating_sub(Self::BASE_WIRE_HANDLE) as usize;
        self.handles
            .get(idx)
            .cloned()
            .unwrap_or_else(|| serde_json::Value::String(format!("$ref(0x{handle:08x})")))
    }

    fn parse_stream(&mut self) -> Result<serde_json::Value> {
        let magic = self.read_u16()?;
        let version = self.read_u16()?;
        if magic != 0xACED || version != 0x0005 {
            bail!("Invalid Java serialization header: {magic:04x} {version:04x}");
        }
        let mut contents = Vec::new();
        while self.pos < self.bytes.len() {
            contents.push(self.read_content(0)?);
        }
        if contents.len() == 1 {
            Ok(serde_json::json!({
                "stream_version": version,
                "content": contents.into_iter().next().unwrap_or(serde_json::Value::Null),
            }))
        } else {
            Ok(serde_json::json!({
                "stream_version": version,
                "contents": contents,
            }))
        }
    }

    fn read_content(&mut self, depth: usize) -> Result<serde_json::Value> {
        if depth > 64 {
            bail!("Java stream recursion limit exceeded");
        }
        let tc = self.read_u8()?;
        match tc {
            0x70 => Ok(serde_json::Value::Null), // TC_NULL
            0x71 => {
                // TC_REFERENCE
                let handle = self.read_u32()?;
                Ok(self.get_handle(handle))
            }
            0x72 => {
                // TC_CLASSDESC
                let desc = self.read_new_class_desc(depth + 1)?;
                Ok(serde_json::json!({
                    "__class_desc": desc.name,
                    "serialVersionUID": desc.serial_version_uid,
                }))
            }
            0x73 => self.read_new_object(depth + 1), // TC_OBJECT
            0x74 => {
                // TC_STRING
                let s = self.read_utf()?;
                let v = serde_json::Value::String(s);
                self.alloc_handle(v.clone());
                Ok(v)
            }
            0x75 => self.read_new_array(depth + 1), // TC_ARRAY
            0x76 => {
                // TC_CLASS
                let desc = self.read_class_desc(depth + 1)?;
                let v = serde_json::json!({
                    "__java_class": desc.map(|d| d.name),
                });
                self.alloc_handle(v.clone());
                Ok(v)
            }
            0x77 => {
                // TC_BLOCKDATA
                let len = self.read_u8()? as usize;
                let data = self.read_bytes(len)?;
                Ok(format_block_data(data))
            }
            0x78 => Ok(serde_json::Value::String("<ENDBLOCKDATA>".to_string())),
            0x79 => {
                // TC_RESET
                self.handles.clear();
                self.class_descs.clear();
                Ok(serde_json::Value::String("<RESET>".to_string()))
            }
            0x7A => {
                // TC_BLOCKDATALONG
                let len = self.read_u32()? as usize;
                let data = self.read_bytes(len)?;
                Ok(format_block_data(data))
            }
            0x7B => {
                // TC_EXCEPTION
                self.handles.clear();
                let ex = self.read_content(depth + 1)?;
                self.handles.clear();
                Ok(serde_json::json!({ "__exception": ex }))
            }
            0x7C => {
                // TC_LONGSTRING
                let s = self.read_long_utf()?;
                let v = serde_json::Value::String(s);
                self.alloc_handle(v.clone());
                Ok(v)
            }
            0x7D => {
                // TC_PROXYCLASSDESC
                let desc = self.read_proxy_class_desc(depth + 1)?;
                Ok(serde_json::json!({ "__proxy_class_desc": desc.name }))
            }
            0x7E => {
                // TC_ENUM
                let desc = self.read_class_desc(depth + 1)?;
                let handle = self.alloc_handle(serde_json::Value::Null);
                let const_name = self.read_content(depth + 1)?;
                let v = serde_json::json!({
                    "__enum": desc.map(|d| d.name),
                    "value": const_name,
                });
                self.set_handle(handle, v.clone());
                Ok(v)
            }
            other => bail!("Unknown Java serialization typecode 0x{other:02x}"),
        }
    }

    fn read_class_desc(&mut self, depth: usize) -> Result<Option<JavaClassDesc>> {
        let tc = self.read_u8()?;
        match tc {
            0x70 => Ok(None), // TC_NULL
            0x71 => {
                let handle = self.read_u32()?;
                Ok(self.class_descs.get(&handle).cloned())
            }
            0x72 => Ok(Some(self.read_new_class_desc(depth + 1)?)),
            0x7D => Ok(Some(self.read_proxy_class_desc(depth + 1)?)),
            other => bail!("Unexpected typecode 0x{other:02x} for classDesc"),
        }
    }

    fn read_new_class_desc(&mut self, depth: usize) -> Result<JavaClassDesc> {
        let name = self.read_utf()?;
        let serial_version_uid = self.read_i64()?;
        let handle = self.alloc_handle(serde_json::json!({ "__class_desc": &name }));
        let flags = self.read_u8()?;
        let field_count = self.read_u16()? as usize;
        let mut fields = Vec::with_capacity(field_count);
        for _ in 0..field_count {
            let type_code = self.read_u8()?;
            let field_name = self.read_utf()?;
            let class_name = if matches!(type_code, b'[' | b'L') {
                match self.read_content(depth + 1)? {
                    serde_json::Value::String(s) => Some(s),
                    other => Some(other.to_string()),
                }
            } else {
                None
            };
            fields.push(JavaFieldDesc {
                type_code,
                name: field_name,
                class_name,
            });
        }
        // classAnnotation: contents until TC_ENDBLOCKDATA (0x78)
        self.skip_until_endblockdata(depth + 1)?;
        let super_class = self.read_class_desc(depth + 1)?.map(Box::new);
        let desc = JavaClassDesc {
            name,
            serial_version_uid,
            flags,
            fields,
            super_class,
        };
        self.class_descs.insert(handle, desc.clone());
        Ok(desc)
    }

    fn read_proxy_class_desc(&mut self, depth: usize) -> Result<JavaClassDesc> {
        let handle = self.alloc_handle(serde_json::json!({ "__proxy_class_desc": true }));
        let count = self.read_u32()? as usize;
        let mut ifaces = Vec::with_capacity(count);
        for _ in 0..count {
            ifaces.push(self.read_utf()?);
        }
        self.skip_until_endblockdata(depth + 1)?;
        let super_class = self.read_class_desc(depth + 1)?.map(Box::new);
        let desc = JavaClassDesc {
            name: format!("Proxy<{}>", ifaces.join(",")),
            serial_version_uid: 0,
            flags: Self::SC_SERIALIZABLE,
            fields: Vec::new(),
            super_class,
        };
        self.class_descs.insert(handle, desc.clone());
        Ok(desc)
    }

    fn skip_until_endblockdata(&mut self, depth: usize) -> Result<Vec<serde_json::Value>> {
        let mut items = Vec::new();
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos] == 0x78 {
                self.pos += 1;
                break;
            }
            items.push(self.read_content(depth + 1)?);
        }
        Ok(items)
    }

    fn read_new_object(&mut self, depth: usize) -> Result<serde_json::Value> {
        let desc = self
            .read_class_desc(depth + 1)?
            .ok_or_else(|| anyhow!("Missing classDesc in TC_OBJECT"))?;
        let handle = self.alloc_handle(serde_json::Value::Null);

        let mut hierarchy = Vec::new();
        let mut cursor = Some(&desc);
        while let Some(c) = cursor {
            hierarchy.push(c.clone());
            cursor = c.super_class.as_deref();
        }
        hierarchy.reverse(); // super -> sub order

        let mut fields_map = serde_json::Map::new();
        let mut annotations = Vec::new();

        for cls in &hierarchy {
            if (cls.flags & Self::SC_SERIALIZABLE) != 0 {
                for field in &cls.fields {
                    let val = self.read_field_value(field.type_code, depth + 1)?;
                    fields_map.insert(field.name.clone(), val);
                }
                if (cls.flags & Self::SC_WRITE_METHOD) != 0 {
                    let extra = self.skip_until_endblockdata(depth + 1)?;
                    annotations.extend(extra);
                }
            } else if (cls.flags & Self::SC_EXTERNALIZABLE) != 0 {
                if (cls.flags & Self::SC_BLOCK_DATA) != 0 {
                    let extra = self.skip_until_endblockdata(depth + 1)?;
                    annotations.extend(extra);
                }
            }
        }

        let mut obj = serde_json::Map::new();
        obj.insert("__class".to_string(), serde_json::Value::String(desc.name));
        obj.insert(
            "serialVersionUID".to_string(),
            serde_json::Value::Number(desc.serial_version_uid.into()),
        );
        if !fields_map.is_empty() {
            obj.insert("fields".to_string(), serde_json::Value::Object(fields_map));
        }
        if !annotations.is_empty() {
            obj.insert(
                "annotations".to_string(),
                serde_json::Value::Array(annotations),
            );
        }

        let val = serde_json::Value::Object(obj);
        self.set_handle(handle, val.clone());
        Ok(val)
    }

    fn read_field_value(&mut self, type_code: u8, depth: usize) -> Result<serde_json::Value> {
        match type_code {
            b'B' => Ok(serde_json::Value::Number((self.read_u8()? as i8).into())),
            b'C' => {
                let code = self.read_u16()?;
                let ch = char::from_u32(code as u32).unwrap_or('\u{FFFD}');
                Ok(serde_json::Value::String(ch.to_string()))
            }
            b'D' => {
                let bits = self.read_u64()?;
                let f = f64::from_bits(bits);
                Ok(serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(f.to_string())))
            }
            b'F' => {
                let bits = self.read_u32()?;
                let f = f32::from_bits(bits) as f64;
                Ok(serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(f.to_string())))
            }
            b'I' => Ok(serde_json::Value::Number(self.read_i32()?.into())),
            b'J' => Ok(serde_json::Value::Number(self.read_i64()?.into())),
            b'S' => Ok(serde_json::Value::Number(self.read_i16()?.into())),
            b'Z' => Ok(serde_json::Value::Bool(self.read_u8()? != 0)),
            b'[' | b'L' => self.read_content(depth + 1),
            other => bail!("Unknown Java field type code '{}'", other as char),
        }
    }

    fn read_new_array(&mut self, depth: usize) -> Result<serde_json::Value> {
        let desc = self
            .read_class_desc(depth + 1)?
            .ok_or_else(|| anyhow!("Missing classDesc in TC_ARRAY"))?;
        let handle = self.alloc_handle(serde_json::Value::Null);
        let len = self.read_i32()?;
        if len < 0 {
            bail!("Negative Java array length {len}");
        }
        let count = len as usize;
        let elem_code = desc.name.as_bytes().get(1).copied().unwrap_or(b'L');
        let mut items = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            items.push(self.read_field_value(elem_code, depth + 1)?);
        }
        let val = serde_json::json!({
            "__array_class": desc.name,
            "items": items,
        });
        self.set_handle(handle, val.clone());
        Ok(val)
    }
}

fn format_block_data(data: &[u8]) -> serde_json::Value {
    if is_printable_utf8(data) {
        serde_json::json!({
            "__block_data_text": String::from_utf8_lossy(data),
        })
    } else {
        serde_json::json!({
            "__block_data_hex": data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
        })
    }
}

pub fn parse_java_serialize(raw: &[u8]) -> Result<serde_json::Value> {
    let mut parser = JavaStreamParser::new(raw);
    parser.parse_stream()
}

fn decode_java_serialize(raw: &[u8]) -> DecodeResponse {
    match parse_java_serialize(raw) {
        Ok(val) => DecodeResponse {
            steps: vec![
                DecodeStep {
                    label: "Raw Bytes".to_string(),
                    meta: format!("{} B", raw.len()),
                    active: false,
                },
                DecodeStep {
                    label: "Java Serialize".to_string(),
                    meta: "AC ED 00 05".to_string(),
                    active: true,
                },
            ],
            output_text: serde_json::to_string_pretty(&val).unwrap_or_default(),
            output_format: "json".to_string(),
            detected_kind: DecoderKind::JavaSerialize,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "Java Serialize".to_string(),
                meta: "parse failed".to_string(),
                active: true,
            }],
            output_text: format_hex_dump(raw),
            output_format: "hex".to_string(),
            detected_kind: DecoderKind::JavaSerialize,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------
// Python Pickle
// ---------------------------------------------------------------------------

fn parse_pickle(raw: &[u8]) -> Result<serde_json::Value> {
    let val: serde_pickle::Value =
        serde_pickle::from_slice(raw, serde_pickle::DeOptions::new())
            .map_err(|e| anyhow!("Pickle decode error: {e}"))?;
    Ok(pickle_to_json(&val))
}

fn pickle_to_json(val: &serde_pickle::Value) -> serde_json::Value {
    match val {
        serde_pickle::Value::None => serde_json::Value::Null,
        serde_pickle::Value::Bool(b) => serde_json::Value::Bool(*b),
        serde_pickle::Value::I64(i) => serde_json::Value::Number((*i).into()),
        serde_pickle::Value::Int(big) => serde_json::Value::String(big.to_string()),
        serde_pickle::Value::F64(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
        serde_pickle::Value::Bytes(bytes) => {
            if is_printable_utf8(bytes) {
                serde_json::Value::String(String::from_utf8_lossy(bytes).into_owned())
            } else {
                serde_json::Value::String(format!("base64:{}", B64.encode(bytes)))
            }
        }
        serde_pickle::Value::String(s) => serde_json::Value::String(s.clone()),
        serde_pickle::Value::List(items) | serde_pickle::Value::Tuple(items) => {
            serde_json::Value::Array(items.iter().map(pickle_to_json).collect())
        }
        serde_pickle::Value::Set(items) | serde_pickle::Value::FrozenSet(items) => {
            serde_json::Value::Array(
                items
                    .iter()
                    .map(|h| serde_json::Value::String(pickle_hashable_to_string(h)))
                    .collect(),
            )
        }
        serde_pickle::Value::Dict(entries) => {
            let mut map = serde_json::Map::new();
            for (k, v) in entries {
                map.insert(pickle_hashable_to_string(k), pickle_to_json(v));
            }
            serde_json::Value::Object(map)
        }
    }
}

fn pickle_hashable_to_string(key: &serde_pickle::HashableValue) -> String {
    match key {
        serde_pickle::HashableValue::None => "null".to_string(),
        serde_pickle::HashableValue::Bool(b) => b.to_string(),
        serde_pickle::HashableValue::I64(i) => i.to_string(),
        serde_pickle::HashableValue::Int(big) => big.to_string(),
        serde_pickle::HashableValue::F64(f) => f.to_string(),
        serde_pickle::HashableValue::Bytes(bytes) => {
            if is_printable_utf8(bytes) {
                String::from_utf8_lossy(bytes).into_owned()
            } else {
                format!("base64:{}", B64.encode(bytes))
            }
        }
        serde_pickle::HashableValue::String(s) => s.clone(),
        serde_pickle::HashableValue::Tuple(items) => {
            let parts: Vec<String> = items.iter().map(pickle_hashable_to_string).collect();
            format!("({})", parts.join(", "))
        }
        serde_pickle::HashableValue::FrozenSet(items) => {
            let parts: Vec<String> = items.iter().map(pickle_hashable_to_string).collect();
            format!("frozenset([{}])", parts.join(", "))
        }
    }
}

fn decode_pickle(raw: &[u8]) -> DecodeResponse {
    match parse_pickle(raw) {
        Ok(val) => DecodeResponse {
            steps: vec![
                DecodeStep {
                    label: "Raw Bytes".to_string(),
                    meta: format!("{} B", raw.len()),
                    active: false,
                },
                DecodeStep {
                    label: "Python Pickle".to_string(),
                    meta: "serde_pickle -> JSON".to_string(),
                    active: true,
                },
            ],
            output_text: serde_json::to_string_pretty(&val).unwrap_or_default(),
            output_format: "json".to_string(),
            detected_kind: DecoderKind::Pickle,
            byte_len: raw.len(),
            oversize: false,
            error: None,
        },
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: "Python Pickle".to_string(),
                meta: "parse failed".to_string(),
                active: true,
            }],
            output_text: format_hex_dump(raw),
            output_format: "hex".to_string(),
            detected_kind: DecoderKind::Pickle,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------
// Custom Formatter
// ---------------------------------------------------------------------------

fn decode_custom(
    raw: &[u8],
    formatter_id: Option<&str>,
    custom_formatters: &[CustomFormatter],
) -> DecodeResponse {
    let Some(fid) = formatter_id.filter(|s| !s.trim().is_empty()) else {
        return DecodeResponse {
            steps: vec![DecodeStep {
                label: "Custom Formatter".to_string(),
                meta: "none selected".to_string(),
                active: true,
            }],
            output_text: String::from_utf8_lossy(raw).into_owned(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Custom,
            byte_len: raw.len(),
            oversize: false,
            error: Some("No custom_formatter_id specified".to_string()),
        };
    };

    let Some(formatter) = custom_formatters.iter().find(|f| f.id == fid) else {
        return DecodeResponse {
            steps: vec![DecodeStep {
                label: "Custom Formatter".to_string(),
                meta: "not found".to_string(),
                active: true,
            }],
            output_text: String::from_utf8_lossy(raw).into_owned(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Custom,
            byte_len: raw.len(),
            oversize: false,
            error: Some(format!("Custom formatter '{fid}' not found")),
        };
    };

    let raw_b64 = B64.encode(raw);
    let raw_hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let raw_utf8 = String::from_utf8_lossy(raw).into_owned();

    let args: Vec<String> = formatter
        .args
        .iter()
        .map(|arg| {
            arg.replace("{base64}", &raw_b64)
                .replace("${RAW_B64}", &raw_b64)
                .replace("{hex}", &raw_hex)
                .replace("{utf8}", &raw_utf8)
        })
        .collect();

    let mut child = match Command::new(&formatter.command)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            return DecodeResponse {
                steps: vec![DecodeStep {
                    label: format!("Custom: {}", formatter.name),
                    meta: "spawn failed".to_string(),
                    active: true,
                }],
                output_text: String::from_utf8_lossy(raw).into_owned(),
                output_format: "text".to_string(),
                detected_kind: DecoderKind::Custom,
                byte_len: raw.len(),
                oversize: false,
                error: Some(format!(
                    "Failed to run formatter '{}': {err}",
                    formatter.command
                )),
            };
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(raw);
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return DecodeResponse {
                        steps: vec![DecodeStep {
                            label: format!("Custom: {}", formatter.name),
                            meta: "timed out".to_string(),
                            active: true,
                        }],
                        output_text: String::new(),
                        output_format: "text".to_string(),
                        detected_kind: DecoderKind::Custom,
                        byte_len: raw.len(),
                        oversize: false,
                        error: Some(format!(
                            "Custom formatter '{}' timed out after 5s",
                            formatter.name
                        )),
                    };
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(err) => {
                return DecodeResponse {
                    steps: vec![DecodeStep {
                        label: format!("Custom: {}", formatter.name),
                        meta: "wait failed".to_string(),
                        active: true,
                    }],
                    output_text: String::new(),
                    output_format: "text".to_string(),
                    detected_kind: DecoderKind::Custom,
                    byte_len: raw.len(),
                    oversize: false,
                    error: Some(format!("Formatter wait error: {err}")),
                };
            }
        }
    }

    match child.wait_with_output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let ok = out.status.success();
            let is_json = is_valid_json_container(out.stdout.as_slice()).is_some();
            DecodeResponse {
                steps: vec![
                    DecodeStep {
                        label: "Raw Bytes".to_string(),
                        meta: format!("{} B", raw.len()),
                        active: false,
                    },
                    DecodeStep {
                        label: format!("Custom: {}", formatter.name),
                        meta: formatter.command.clone(),
                        active: true,
                    },
                ],
                output_text: if ok {
                    stdout
                } else if !stdout.is_empty() {
                    stdout
                } else {
                    stderr.clone()
                },
                output_format: if is_json { "json" } else { "text" }.to_string(),
                detected_kind: DecoderKind::Custom,
                byte_len: raw.len(),
                oversize: false,
                error: if ok {
                    None
                } else {
                    Some(format!(
                        "Formatter exited with {}: {}",
                        out.status,
                        stderr.trim()
                    ))
                },
            }
        }
        Err(err) => DecodeResponse {
            steps: vec![DecodeStep {
                label: format!("Custom: {}", formatter.name),
                meta: "output read error".to_string(),
                active: true,
            }],
            output_text: String::new(),
            output_format: "text".to_string(),
            detected_kind: DecoderKind::Custom,
            byte_len: raw.len(),
            oversize: false,
            error: Some(err.to_string()),
        },
    }
}
