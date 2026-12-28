// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reading old binary Visio files (.vss stencils, .vsd drawings; Visio 2003–2010 format).
//!
//! The file is an OLE compound document with one "VisioDocument" stream. Inside, a trailer
//! points to a tree of sub-streams (some LZ-compressed). Leaf streams are either blobs
//! (pictures, text) or lists of "chunks" holding shape cells (transform, line, fill, geometry).


#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub typ: u32,
    pub offset: u32,
    pub length: u32,
    pub format: u16,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub typ: u32,
    pub id: u32,
    #[cfg_attr(not(debug_assertions), allow(dead_code))] // read only by the development-only diagnostics
    pub level: u16,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub typ: u32,
    pub index: u32,
    pub format: u16,
    pub children: Vec<Node>,
    pub chunks: Vec<Chunk>,
    pub blob: Vec<u8>,
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    d.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).unwrap_or(0)
}

pub fn u32_at(d: &[u8], o: usize) -> u32 {
    d.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).unwrap_or(0)
}

pub fn f64_at(d: &[u8], o: usize) -> f64 {
    d.get(o..o + 8).map(|s| f64::from_le_bytes(s.try_into().unwrap())).unwrap_or(0.0)
}

/// Visio's LZ77-style stream compression (4 KB window, flag byte per 8 items).
pub fn decompress(input: &[u8]) -> Vec<u8> {
    decompress_within(input, crate::limits::MAX_PART_BYTES)
}

/// As `decompress`, but stops once the output passes `cap` bytes.
pub fn decompress_within(input: &[u8], cap: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len().saturating_mul(3).min(64 * 1024 * 1024));
    let mut window = [0u8; 4096];
    let mut pos = 0usize;
    let mut i = 0usize;
    while i < input.len() {
        // No stream unpacks past the limit for one part of a file.
        if out.len() as u64 > cap {
            break;
        }
        let flag = input[i];
        i += 1;
        let mut mask = 1u8;
        for _ in 0..8 {
            if i >= input.len() {
                break;
            }
            if flag & mask != 0 {
                window[pos & 4095] = input[i];
                out.push(input[i]);
                i += 1;
                pos += 1;
            } else {
                if i + 1 >= input.len() {
                    i = input.len();
                    break;
                }
                let (a1, a2) = (input[i] as usize, input[i + 1] as usize);
                i += 2;
                let len = (a2 & 15) + 3;
                let mut p = ((a2 & 0xF0) << 4) | a1;
                if p > 4078 {
                    p -= 4078;
                } else {
                    p += 18;
                }
                for j in 0..len {
                    let b = window[(p + j) & 4095];
                    window[(pos + j) & 4095] = b;
                    out.push(b);
                }
                pos += len;
            }
            mask = mask.wrapping_shl(1);
        }
    }
    out
}

fn read_pointer(d: &[u8], o: usize) -> Pointer {
    Pointer { typ: u32_at(d, o) & 0xffff, offset: u32_at(d, o + 8), length: u32_at(d, o + 12), format: u16_at(d, o + 16) }
}

pub struct File {
    #[cfg_attr(not(debug_assertions), allow(dead_code))] // read only by the development-only diagnostics
    pub version: u8,
    pub root: Node,
}

fn stream_bytes(doc: &[u8], ptr: &Pointer) -> (Vec<u8>, usize) {
    let (o, l) = (ptr.offset as usize, ptr.length as usize);
    let raw = doc.get(o..o.saturating_add(l).min(doc.len())).unwrap_or(&[]);
    if ptr.format & 2 == 2 { (decompress(raw), 4) } else { (raw.to_vec(), 0) }
}

/// Pointer list of a stream that holds sub-streams.
fn pointers(data: &[u8], shift: usize) -> Vec<(u32, Pointer)> {
    // Layout: [offset] ... at offset+shift-4: list size, pointer count, 4 unknown bytes, pointers.
    let off = u32_at(data, shift) as usize;
    let Some(base) = (off + shift).checked_sub(4) else { return vec![] };
    if base + 12 > data.len() {
        return vec![];
    }
    let count = u32_at(data, base + 4) as usize;
    let mut out = Vec::new();
    let mut o = base + 12;
    for i in 0..count.min(100_000) {
        if o + 18 > data.len() {
            break;
        }
        let p = read_pointer(data, o);
        o += 18;
        if p.typ != 0 {
            out.push((i as u32, p));
        }
    }
    out
}

/// Read chunks from a chunk-list stream. Trailers vary by chunk type, so after each chunk's data
/// we try the possible trailer lengths and keep the one where a sensible header follows.
fn chunks(data: &[u8]) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut o = 0usize;
    let header_ok = |o: usize| -> bool {
        if o + 19 > data.len() {
            return o >= data.len();
        }
        let t = u32_at(data, o);
        let len = u32_at(data, o + 12) as usize;
        let level = u16_at(data, o + 16);
        t > 0 && t < 0x200 && level < 16 && o + 19 + len <= data.len()
    };
    while o < data.len() {
        while o < data.len() && data[o] == 0 {
            o += 1;
        }
        if o + 19 > data.len() {
            break;
        }
        let typ = u32_at(data, o);
        let id = u32_at(data, o + 4);
        let list = u32_at(data, o + 8);
        let len = u32_at(data, o + 12) as usize;
        let level = u16_at(data, o + 16);
        let start = o + 19;
        if typ == 0 || typ >= 0x200 || start + len > data.len() {
            break;
        }
        out.push(Chunk { typ, id, level, data: data[start..start + len].to_vec() });
        let end = start + len;
        // Trailer length by Visio's rules for this chunk kind...
        let unk = data[o + 18];
        let mut trailer = 0usize;
        if list != 0 || [0x71, 0x70, 0x6b, 0x6a, 0x69, 0x66, 0x65, 0x64, 0x2c, 0x0d].contains(&typ) {
            trailer += 8;
        }
        if list != 0 || (level == 2 && unk == 0x55) || (level == 2 && unk == 0x54 && typ == 0xaa) || (level == 3 && unk != 0x50 && unk != 0x54) {
            trailer += 4;
        }
        if [0x64, 0x65, 0x66, 0x69, 0x6a, 0x6b, 0x6f, 0x71, 0x92, 0xa9, 0xb4, 0xb6, 0xb9, 0xc7].contains(&typ) && trailer != 12 && trailer != 4 {
            trailer += 4;
        }
        if [0x1f, 0xc9, 0x2d, 0xd1].contains(&typ) {
            trailer = 0;
        }
        let next_ok = |n: usize| {
            let mut k = n;
            while k < data.len() && data[k] == 0 {
                k += 1;
            }
            header_ok(k)
        };
        // ...falling back to whichever trailer leads to a sensible next header.
        o = if next_ok(end + trailer) {
            end + trailer
        } else {
            [0usize, 4, 8, 12, 16].iter().map(|t| end + t).find(|&n| next_ok(n)).unwrap_or(end + trailer)
        };
    }
    out
}

fn walk(doc: &[u8], ptr: &Pointer, index: u32, depth: u32, seen: &mut std::collections::HashSet<u32>, budget: &mut u64) -> Node {
    let mut node = Node { typ: ptr.typ, index, format: ptr.format, ..Default::default() };
    if depth > 12 || !seen.insert(ptr.offset) || *budget == 0 {
        return node;
    }
    let (data, shift) = stream_bytes(doc, ptr);
    // Streams may overlap in the file, so what they add up to once unpacked is counted, and stops at the limit for a whole file.
    *budget = budget.saturating_sub(data.len() as u64);
    match ptr.format >> 4 {
        0x4 | 0x5 | 0x0 => {
            node.blob = data.clone();
            if ptr.format >> 4 == 0x5 && ptr.typ != 0x16 {
                for (i, p) in pointers(&data, shift) {
                    node.children.push(walk(doc, &p, i, depth + 1, seen, budget));
                }
            }
        }
        0xd | 0xc | 0x8 => {
            node.chunks = chunks(&data);
            node.blob = data;
        }
        _ => node.blob = data,
    }
    node
}

pub fn parse(bytes: &[u8]) -> Result<File, String> {
    let mut cf = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).map_err(|_| "not an old-format Visio file".to_string())?;
    let doc = crate::limits::read_capped(cf.open_stream("/VisioDocument").map_err(|_| "no Visio drawing inside this file".to_string())?, crate::limits::MAX_PART_BYTES)?;
    let version = *doc.get(0x1A).unwrap_or(&0);
    if version < 11 {
        return Err(format!("Visio version {version} files (before Visio 2003) aren't supported"));
    }
    let trailer = read_pointer(&doc, 0x24);
    let mut seen = std::collections::HashSet::new();
    let mut budget = crate::limits::MAX_ARCHIVE_TOTAL_BYTES / 2;
    let mut root = Node { typ: trailer.typ, format: trailer.format, ..Default::default() };
    let (data, shift) = stream_bytes(&doc, &trailer);
    for (i, p) in pointers(&data, shift) {
        root.children.push(walk(&doc, &p, i, 1, &mut seen, &mut budget));
    }
    Ok(File { version, root })
}

/// Text summary of the stream tree, for diagnostics.
#[cfg_attr(not(debug_assertions), allow(dead_code))] // used only by the development-only `--vss-dump`
pub fn dump(n: &Node, depth: usize, out: &mut String) {
    use std::fmt::Write;
    let mut kinds: std::collections::BTreeMap<u32, usize> = Default::default();
    for c in &n.chunks {
        *kinds.entry(c.typ).or_default() += 1;
    }
    let _ = writeln!(
        out,
        "{}{:#04x}[{}] fmt={:#x} blob={} chunks={:?}",
        "  ".repeat(depth),
        n.typ,
        n.index,
        n.format,
        n.blob.len(),
        kinds.iter().map(|(k, v)| format!("{k:#x}x{v}")).collect::<Vec<_>>()
    );
    if std::env::var_os("VSS_BLOB").is_some() && n.format >> 4 != 0xd && n.children.is_empty() && !n.blob.is_empty() && n.blob.len() < 400 {
        let txt: String = n.blob.chunks(2).map(|c| { let v = u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]); if (32..127).contains(&v) { v as u8 as char } else { '.' } }).collect();
        let h: Vec<String> = n.blob.iter().take(64).map(|b| format!("{b:02x}")).collect();
        let _ = writeln!(out, "{}  utf16: {}\n{}  hex: {}", "  ".repeat(depth), txt, "  ".repeat(depth), h.join(" "));
    }
    if let Ok(want) = std::env::var("VSS_CHUNKS") {
        for c in n.chunks.iter().filter(|c| want.split(',').any(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).ok() == Some(c.typ))).take(6) {
            let h: Vec<String> = c.data.iter().take(80).map(|b| format!("{b:02x}")).collect();
            let _ = writeln!(out, "{}  chunk {:#x} id={} lvl={} len={}: {}", "  ".repeat(depth), c.typ, c.id, c.level, c.data.len(), h.join(" "));
        }
    }
    if std::env::var_os("VSS_HEX").is_some() && n.format >> 4 == 0xd {
        let h: Vec<String> = n.blob.iter().take(std::env::var("VSS_HEX").ok().and_then(|v| v.parse().ok()).unwrap_or(96)).map(|b| format!("{b:02x}")).collect();
        let _ = writeln!(out, "{}  hex: {}", "  ".repeat(depth), h.join(" "));
    }
    if depth < 8 {
        for c in n.children.iter().take(if std::env::var_os("VSS_ALL").is_some() { 100000 } else if depth >= 3 { 12 } else { 40 }) {
            dump(c, depth + 1, out);
        }
    }
}
