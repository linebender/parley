// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::backend::{DiscoveredFace, DiscoveredFamilies, DiscoveredFamily, Discovery};
use crate::{Face, FaceAttributes, FontStyle, FontWeight, FontWidth, GenericFamily, SystemFonts};

const fn assert_send_sync<T: Send + Sync>() {}
const _: () = assert_send_sync::<SystemFonts>();

fn entry(name: &str, index: u32, aliases: &[&str]) -> DiscoveredFace {
    DiscoveredFace {
        #[cfg(target_os = "android")]
        postscript_name: name.into(),
        family: name.into(),
        aliases: aliases.iter().map(|s| (*s).into()).collect(),
        face: Face {
            path: "example.ttc".into(),
            index,
            attributes: None,
        },
    }
}

#[test]
fn families_group_faces_without_reading_the_file() {
    let fonts = SystemFonts::from_discovery(Discovery {
        families: DiscoveredFamilies::Eager(vec![
            entry("Example", 2, &["Exemple"]),
            entry("EXAMPLE", 0, &["Exemple", "Beispiel"]),
            entry("Example", 2, &[]),
        ]),
        ..Discovery::default()
    });
    let family = fonts.family_index("exemple").unwrap();
    assert_eq!(fonts.families().collect::<Vec<_>>(), [(family, "Example")]);
    assert_eq!(fonts.aliases(family), ["Exemple", "Beispiel"]);
    assert_eq!(fonts.family_name(family), Some("Example"));
    let [first, second] = fonts.faces(family) else {
        panic!("expected two distinct faces")
    };
    assert_eq!(first.path, second.path);
    assert_eq!((first.index, second.index), (2, 0));
}

#[test]
fn family_indices_are_dense_and_round_trip() {
    let empty = SystemFonts::from_discovery(Discovery::default());
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    assert_eq!(empty.family_at(0), None);

    let fonts = SystemFonts::from_discovery(Discovery {
        families: DiscoveredFamilies::Eager(vec![entry("Alpha", 0, &[]), entry("Beta", 1, &[])]),
        ..Discovery::default()
    });
    assert!(!fonts.is_empty());
    assert_eq!(fonts.len(), 2);
    for (pos, (idx, _)) in fonts.families().enumerate() {
        assert_eq!(idx.to_usize(), pos);
        assert_eq!(fonts.family_at(pos), Some(idx));
    }
    assert_eq!(fonts.family_at(2), None);
}

#[test]
fn primary_names_win_over_aliases_and_generic_order_is_preserved() {
    let fonts = SystemFonts::from_discovery(Discovery {
        families: DiscoveredFamilies::Eager(vec![
            entry("One", 0, &["Two", "Één"]),
            entry("Two", 1, &[]),
        ]),
        generics: ["Missing", "Two", "één", "One"]
            .map(|name| (GenericFamily::Serif, name.into()))
            .into(),
        ..Discovery::default()
    });
    let one = fonts.family_index("One").unwrap();
    let two = fonts.family_index("Two").unwrap();
    assert_ne!(one, two);
    assert_eq!(fonts.aliases(one), ["Één"]);
    assert_eq!(fonts.family_index("ÉÉN"), Some(one));
    assert_eq!(
        fonts.generic_families(GenericFamily::Serif),
        [two, one, one]
    );
    assert!(fonts.generic_families(GenericFamily::Emoji).is_empty());
}

#[test]
fn lazy_discovery_merges_families_deduplicates_generics_and_caches_faces() {
    let fonts = SystemFonts::from_discovery(Discovery {
        families: DiscoveredFamilies::Lazy(vec![
            DiscoveredFamily {
                name: "Noto Sans".into(),
                aliases: vec!["Noto Sans Regular".into(), "Other".into()],
            },
            DiscoveredFamily {
                name: "NOTO SANS".into(),
                aliases: vec!["Noto Sans Regular".into(), "Noto".into()],
            },
            DiscoveredFamily {
                name: "Other".into(),
                aliases: vec![],
            },
        ]),
        generics: ["Missing", "Noto", "Noto Sans", "Other", "other"]
            .map(|name| (GenericFamily::SansSerif, name.into()))
            .into(),
        deduplicate_generics: true,
        backend: None,
    });

    let noto = fonts.family_index("noto sans").unwrap();
    let other = fonts.family_index("other").unwrap();
    assert_ne!(noto, other);
    assert_eq!(fonts.family_name(noto), Some("Noto Sans"));
    assert_eq!(fonts.aliases(noto), ["Noto Sans Regular", "Noto"]);
    assert_eq!(fonts.family_index("Noto"), Some(noto));
    assert_eq!(
        fonts.generic_families(GenericFamily::SansSerif),
        [noto, other]
    );

    let loads = AtomicUsize::new(0);
    let expected = [
        Face {
            path: "noto.ttc".into(),
            index: 0,
            attributes: Some(FaceAttributes {
                width: Some(FontWidth::NORMAL),
                style: Some(FontStyle::Normal),
                weight: Some(FontWeight::NORMAL),
            }),
        },
        Face {
            path: "noto.ttc".into(),
            index: 0,
            attributes: Some(FaceAttributes {
                width: Some(FontWidth::CONDENSED),
                style: Some(FontStyle::Italic),
                weight: Some(FontWeight::BOLD),
            }),
        },
    ];
    let loaded = fonts.faces_with(noto, |name| {
        assert_eq!(name, "Noto Sans");
        loads.fetch_add(1, Ordering::Relaxed);
        vec![
            Face {
                path: "noto.ttc".into(),
                index: 0,
                attributes: Some(FaceAttributes {
                    width: Some(FontWidth::NORMAL),
                    style: Some(FontStyle::Normal),
                    weight: Some(FontWeight::NORMAL),
                }),
            },
            Face {
                path: "noto.ttc".into(),
                index: 0,
                attributes: Some(FaceAttributes {
                    width: Some(FontWidth::CONDENSED),
                    style: Some(FontStyle::Italic),
                    weight: Some(FontWeight::BOLD),
                }),
            },
        ]
    });
    assert_eq!(loaded, expected);
    assert_eq!(loads.load(Ordering::Relaxed), 1);

    let cached = fonts.faces_with(noto, |_| {
        loads.fetch_add(1, Ordering::Relaxed);
        Vec::new()
    });
    assert_eq!(cached, expected);
    assert_eq!(fonts.faces(noto), expected);
    assert_eq!(loads.load(Ordering::Relaxed), 1);
}

#[test]
fn family_names_use_default_case_folding_without_normalization() {
    let fonts = SystemFonts::from_discovery(Discovery {
        families: DiscoveredFamilies::Eager(vec![
            entry("Straße", 0, &["Σ", "Å"]),
            entry("STRASSE", 1, &["ς"]),
        ]),
        generics: vec![(GenericFamily::Serif, "σ".into())],
        ..Discovery::default()
    });
    let family = fonts.family_index("strasse").unwrap();
    assert_eq!(fonts.faces(family).len(), 2);
    assert_eq!(fonts.family_name(family), Some("Straße"));
    assert_eq!(fonts.aliases(family), ["Σ", "Å"]);
    assert_eq!(fonts.family_index("ς"), Some(family));
    assert_eq!(fonts.generic_families(GenericFamily::Serif), [family]);
    assert_eq!(fonts.family_index("å"), Some(family));
    assert_eq!(fonts.family_index("a\u{030a}"), None);
}

type NameRecordSpec<'a> = (u16, u16, u16, u16, &'a str);

fn build_name_table(records: &[NameRecordSpec<'_>]) -> Vec<u8> {
    let mut sorted: Vec<_> = records.to_vec();
    sorted
        .sort_by_key(|&(platform, encoding, lang, name_id, _)| (platform, encoding, lang, name_id));

    let count = u16::try_from(sorted.len()).expect("record count fits in u16");
    let string_offset = 6 + count * 12;
    let mut table = Vec::new();
    table.extend_from_slice(&0_u16.to_be_bytes());
    table.extend_from_slice(&count.to_be_bytes());
    table.extend_from_slice(&string_offset.to_be_bytes());

    let mut storage = Vec::new();
    for (platform, encoding, lang, name_id, text) in sorted {
        let encoded: Vec<u8> = if platform == 1 && encoding == 0 {
            text.as_bytes().to_vec()
        } else {
            text.encode_utf16().flat_map(u16::to_be_bytes).collect()
        };
        let offset = u16::try_from(storage.len()).expect("string offset fits in u16");
        let length = u16::try_from(encoded.len()).expect("string length fits in u16");
        table.extend_from_slice(&platform.to_be_bytes());
        table.extend_from_slice(&encoding.to_be_bytes());
        table.extend_from_slice(&lang.to_be_bytes());
        table.extend_from_slice(&name_id.to_be_bytes());
        table.extend_from_slice(&length.to_be_bytes());
        table.extend_from_slice(&offset.to_be_bytes());
        storage.extend_from_slice(&encoded);
    }
    table.extend_from_slice(&storage);
    table
}

fn build_sfnt(records: &[NameRecordSpec<'_>]) -> Vec<u8> {
    let name_table = build_name_table(records);
    let table_offset = 12_u32 + 16;
    let table_len = u32::try_from(name_table.len()).expect("name table fits in u32");

    let mut sfnt = Vec::new();
    sfnt.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    sfnt.extend_from_slice(&1_u16.to_be_bytes());
    sfnt.extend_from_slice(&16_u16.to_be_bytes());
    sfnt.extend_from_slice(&0_u16.to_be_bytes());
    sfnt.extend_from_slice(&0_u16.to_be_bytes());
    sfnt.extend_from_slice(b"name");
    sfnt.extend_from_slice(&0_u32.to_be_bytes());
    sfnt.extend_from_slice(&table_offset.to_be_bytes());
    sfnt.extend_from_slice(&table_len.to_be_bytes());
    sfnt.extend_from_slice(&name_table);
    sfnt
}

fn build_ttc(face_records: &[&[NameRecordSpec<'_>]]) -> Vec<u8> {
    let num_fonts = u32::try_from(face_records.len()).expect("font count fits in u32");
    let header_len = 12 + face_records.len() * 4;
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&num_fonts.to_be_bytes());
    out.resize(header_len, 0);

    for (i, records) in face_records.iter().enumerate() {
        let font_offset = u32::try_from(out.len()).expect("font offset fits in u32");
        let slot = 12 + i * 4;
        out[slot..slot + 4].copy_from_slice(&font_offset.to_be_bytes());

        let name_table = build_name_table(records);
        let table_offset = font_offset + 12 + 16;
        let table_len = u32::try_from(name_table.len()).expect("name table fits in u32");

        out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&16_u16.to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(b"name");
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&table_offset.to_be_bytes());
        out.extend_from_slice(&table_len.to_be_bytes());
        out.extend_from_slice(&name_table);
    }
    out
}

#[test]
fn scan_prefers_typographic_name_and_ranks_english_first() {
    let data = build_sfnt(&[
        (3, 1, 0x0409, 1, "Legacy Bold"),
        (3, 1, 0x0409, 6, "Example-Bold"),
        (3, 1, 0x040C, 16, "Exemple"),
        (1, 0, 0, 16, "Example Mac"),
        (3, 1, 0x0409, 16, "Example"),
        (0, 3, 0, 16, ""),
    ]);
    let mut faces = Vec::new();
    crate::scan::scan_data(&data, std::path::Path::new("example.ttf"), &mut faces);
    let [face] = faces.as_slice() else {
        panic!("expected one discovered face");
    };
    assert_eq!(face.family, "Example");
    assert_eq!(face.face.index, 0);
    assert!(
        face.aliases.contains(&"Exemple".to_owned()),
        "French alias missing"
    );
    assert!(
        face.aliases.contains(&"Example Mac".to_owned()),
        "Mac alias missing"
    );
    assert!(
        !face
            .aliases
            .iter()
            .any(|a| a == "Legacy Bold" || a.is_empty()),
        "unexpected alias: {:?}",
        face.aliases
    );
}

#[test]
fn scan_falls_back_to_family_name_when_typographic_absent() {
    let data = build_sfnt(&[
        (3, 1, 0x0411, 1, "日本語"),
        (1, 0, 0, 1, "Japanese"),
        (3, 1, 0x0409, 6, "Japanese-Regular"),
    ]);
    let mut faces = Vec::new();
    crate::scan::scan_data(&data, std::path::Path::new("jp.ttf"), &mut faces);
    let [face] = faces.as_slice() else {
        panic!("expected one discovered face");
    };
    assert_eq!(face.family, "Japanese");
    assert_eq!(face.aliases, ["日本語"]);
}

#[test]
fn scan_skips_faces_without_postscript_names_without_renumbering() {
    let data = build_ttc(&[
        &[
            (3, 1, 0x0409, 1, "First"),
            (3, 1, 0x0409, 6, "First-Regular"),
        ],
        &[(3, 1, 0x0409, 1, "Skipped")],
        &[
            (3, 1, 0x0409, 16, "Third"),
            (3, 1, 0x0409, 6, "Third-Regular"),
        ],
    ]);
    let mut faces = Vec::new();
    crate::scan::scan_data(&data, std::path::Path::new("example.ttc"), &mut faces);
    let [first, third] = faces.as_slice() else {
        panic!("expected two discovered faces");
    };
    assert_eq!((first.family.as_str(), first.face.index), ("First", 0));
    assert_eq!((third.family.as_str(), third.face.index), ("Third", 2));
}

#[test]
fn scan_ignores_invalid_data() {
    let mut faces = Vec::new();
    crate::scan::scan_data(b"not a font", std::path::Path::new("bad.ttf"), &mut faces);
    assert!(faces.is_empty(), "invalid bytes should yield no faces");
}

#[cfg(target_os = "windows")]
#[test]
fn dwrite_discovers_faces_lazily_and_resolves_fallbacks() {
    use crate::{Language, Script, script};

    let fonts = SystemFonts::new().expect("DirectWrite discovery should succeed");
    let segoe = fonts.family_index("Segoe UI").expect("system UI family");
    assert_eq!(fonts.generic_families(GenericFamily::SystemUi), [segoe]);
    assert!(fonts.families[segoe.to_usize()].faces.get().is_none());
    let faces = fonts.faces(segoe);
    assert!(!faces.is_empty());
    for (i, face) in faces.iter().enumerate() {
        assert!(face.path.is_file());
        assert!(!faces[..i].contains(face));
    }

    let latin = Script::from_bytes(*b"Latn");
    let en = Language::parse("en").unwrap();
    let family = fonts
        .fallback_for_text(script::sample(latin).unwrap(), Some(en))
        .expect("expected Latin fallback family");
    let mut families = Vec::new();
    fonts.fallback_families(latin, Some(en), &mut families);
    assert_eq!(families, [family]);
}

#[cfg(target_vendor = "apple")]
mod coretext_tests {
    use crate::{GenericFamily, Language, Script, SystemFonts};

    #[test]
    fn discovers_system_families_and_generics() {
        let fonts = SystemFonts::new().expect("CoreText discovery should succeed");
        assert!(
            fonts.families().len() > 0,
            "expected installed system families"
        );

        for name in ["Helvetica", "Courier", "Apple Color Emoji", ".SF NS"] {
            let family = fonts
                .family_index(name)
                .unwrap_or_else(|| panic!("expected macOS system family {name:?}"));
            let faces = fonts.faces(family);
            assert!(!faces.is_empty(), "expected faces for {name:?}");
            assert!(
                faces.iter().all(|face| face.path.is_file()),
                "expected existing font files for {name:?}"
            );
        }

        for generic in [
            GenericFamily::SansSerif,
            GenericFamily::Serif,
            GenericFamily::Monospace,
            GenericFamily::SystemUi,
            GenericFamily::Emoji,
        ] {
            assert!(
                !fonts.generic_families(generic).is_empty(),
                "expected generic mapping for {generic:?}"
            );
        }
    }

    #[test]
    fn fallback_families_and_text_resolve_installed_families() {
        let fonts = SystemFonts::new().expect("CoreText discovery should succeed");

        let mut families = Vec::with_capacity(8);
        for (tag, lang) in [
            (*b"Latn", None),
            (*b"Arab", None),
            (*b"Thai", None),
            (*b"Hira", None),
            (*b"Hani", None),
            (*b"Hani", Some("zh-TW")),
            (*b"Hani", Some("ja")),
        ] {
            let script = Script::from_bytes(tag);
            let language = lang.map(|l| Language::parse(l).expect("valid language"));
            fonts.fallback_families(script, language, &mut families);
            assert!(
                !families.is_empty(),
                "expected fallback families for ({script:?}, {lang:?})"
            );
        }

        let capacity = families.capacity();
        fonts.fallback_families(Script::UNKNOWN, None, &mut families);
        assert!(
            families.is_empty(),
            "previous recommendations must be cleared"
        );
        assert_eq!(families.capacity(), capacity);

        assert_eq!(fonts.fallback_for_text("", None), None);
        assert!(
            fonts.fallback_for_text("Hello", None).is_some(),
            "expected fallback for Latin text"
        );
        let emoji = fonts
            .fallback_for_text("😀", None)
            .expect("expected fallback for emoji");
        assert_eq!(fonts.family_name(emoji), Some("Apple Color Emoji"));

        let ja = Language::parse("ja").expect("valid language");
        let zh_tw = Language::parse("zh-TW").expect("valid language");
        let ja_family = fonts
            .fallback_for_text("今", Some(ja))
            .expect("expected fallback for Japanese Han");
        // Text fallback has no Heiti workaround for omitted `hvgl` faces.
        let zh_tw_name = crate::backend::Backend
            .fallback_for_text("今", Some(zh_tw))
            .unwrap();
        assert_ne!(fonts.family_name(ja_family), Some(zh_tw_name.as_str()));
        assert_eq!(
            fonts.fallback_for_text("今", Some(zh_tw)),
            fonts.family_index(&zh_tw_name)
        );
    }
}

#[cfg(all(
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ),
    not(target_env = "ohos"),
))]
mod fontconfig_tests {
    use std::sync::Arc;
    use std::thread;

    use crate::{GenericFamily, Language, Script, SystemFonts};

    #[test]
    fn discovers_families_lazily_and_resolves_fallbacks() {
        let fonts = Arc::new(SystemFonts::new().expect("Fontconfig discovery should succeed"));
        if fonts.is_empty() {
            return;
        }

        let (first_idx, first_name) = fonts.families().next().expect("non-empty catalog");
        assert_eq!(fonts.family_index(first_name), Some(first_idx));

        let other = Arc::clone(&fonts);
        let handle = thread::spawn(move || other.faces(first_idx).len());
        let faces = fonts.faces(first_idx);
        let other_len = handle.join().expect("worker thread should succeed");
        assert_eq!(faces.len(), other_len);
        assert!(
            faces.iter().all(|face| !face.path.as_os_str().is_empty()),
            "discovered faces should carry file paths"
        );

        let has_any_generic = [
            GenericFamily::SansSerif,
            GenericFamily::Serif,
            GenericFamily::Monospace,
        ]
        .iter()
        .any(|&g| !fonts.generic_families(g).is_empty());
        assert!(
            has_any_generic,
            "expected at least one generic family mapping"
        );

        let mut fallbacks = Vec::new();
        fonts.fallback_families(Script::from_bytes(*b"Latn"), None, &mut fallbacks);
        assert!(!fallbacks.is_empty(), "expected Latin fallback family");

        let en = Language::parse("en").expect("valid language");
        assert_eq!(fonts.fallback_for_text("", Some(en)), None);
        assert!(
            fonts.fallback_for_text("Hello", Some(en)).is_some(),
            "expected text fallback for Latin text"
        );
    }
}
