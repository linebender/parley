// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

#[cfg(not(target_family = "wasm"))]
use std::fs::File;
use std::path::Path;

use read_fonts::tables::name;
use read_fonts::types::NameId;
use read_fonts::{FileRef, FontRef, TableProvider as _};

use crate::Face;
use crate::backend::DiscoveredFace;

#[cfg(not(target_family = "wasm"))]
pub(crate) fn scan_paths(
    paths: impl IntoIterator<Item = impl AsRef<Path>>,
    out: &mut Vec<DiscoveredFace>,
) {
    for path in paths {
        scan_file(path.as_ref(), out);
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn scan_file(path: &Path, out: &mut Vec<DiscoveredFace>) {
    let Ok(file) = File::open(path) else {
        return;
    };
    let Ok(metadata) = file.metadata() else {
        return;
    };
    if !metadata.is_file() || metadata.len() == 0 {
        return;
    }
    #[allow(unsafe_code, reason = "mmap font file for name scanning")]
    // SAFETY: Regular non-empty file; `mapped` stays local (standard OS mmap caveat applies).
    let Ok(mapped) = (unsafe { memmap2::Mmap::map(&file) }) else {
        return;
    };
    scan_data(&mapped, path, out);
}

pub(crate) fn scan_data(data: &[u8], path: &Path, out: &mut Vec<DiscoveredFace>) {
    let Ok(font_file) = FileRef::new(data) else {
        return;
    };
    match font_file {
        FileRef::Font(font) => scan_font(&font, path, 0, out),
        FileRef::Collection(collection) => {
            for index in 0..collection.len() {
                let Ok(font) = collection.get(index) else {
                    continue;
                };
                scan_font(&font, path, index, out);
            }
        }
    }
}

fn scan_font(font: &FontRef<'_>, path: &Path, index: u32, out: &mut Vec<DiscoveredFace>) {
    // Skip `hvgl` fonts; renderers cannot draw them and CoreText fallback relies on this.
    if font
        .table_data(read_fonts::types::Tag::new(b"hvgl"))
        .is_some()
    {
        return;
    }
    let Ok(name_table) = font.name() else {
        return;
    };
    #[cfg(target_os = "android")]
    let Some((postscript_name, _)) = names_for_id(&name_table, NameId::POSTSCRIPT_NAME) else {
        return;
    };
    #[cfg(not(target_os = "android"))]
    if !name_table.name_record().iter().any(|record| {
        record.name_id() == NameId::POSTSCRIPT_NAME
            && record.string(name_table.string_data()).is_ok()
    }) {
        return;
    }
    let Some((family, aliases)) = family_names(&name_table) else {
        return;
    };
    out.push(DiscoveredFace {
        #[cfg(target_os = "android")]
        postscript_name,
        family,
        aliases,
        face: Face {
            path: path.to_path_buf(),
            index,
            attributes: None,
        },
    });
}

fn family_names(name_table: &name::Name<'_>) -> Option<(String, Vec<String>)> {
    names_for_id(name_table, NameId::TYPOGRAPHIC_FAMILY_NAME)
        .or_else(|| names_for_id(name_table, NameId::FAMILY_NAME))
}

fn names_for_id(name_table: &name::Name<'_>, id: NameId) -> Option<(String, Vec<String>)> {
    let string_data = name_table.string_data();
    let mut best: Option<(u8, String)> = None;
    let mut others = Vec::new();
    for record in name_table
        .name_record()
        .iter()
        .filter(|record| record.name_id() == id)
    {
        let Ok(raw) = record.string(string_data) else {
            continue;
        };
        let value: String = raw.chars().collect();
        if value.is_empty() {
            continue;
        }
        let rank = match record.language_id() {
            0x0409 => 3,
            0 => 2,
            _ => 1,
        };
        match &mut best {
            Some((best_rank, best_name)) if rank > *best_rank => {
                let previous = std::mem::replace(best_name, value);
                *best_rank = rank;
                others.push(previous);
            }
            None => {
                best = Some((rank, value));
            }
            Some(_) => {
                others.push(value);
            }
        }
    }
    let (_, primary) = best?;
    Some((primary, others))
}
