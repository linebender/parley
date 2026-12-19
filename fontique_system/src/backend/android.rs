// Copyright 2024 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::io;
use std::path::Path;
use std::str::FromStr;

use hashbrown::HashMap;
use roxmltree::{Document, Node};

use super::{DiscoveredFace, DiscoveredFamilies, Discovery};
use crate::{
    Face, Family, FamilyIndex, GenericFamily, Language, NameKey, Script, SystemFonts, scan,
};
use unicase::UniCase;

// TODO: Use actual generic families here, where available, when fonts.xml is properly parsed.
//       system-ui should map to `variant="compact"` in some scripts during fallback resolution.
const DEFAULT_GENERIC_FAMILIES: &[(GenericFamily, &[&str])] = &[
    (
        GenericFamily::SansSerif,
        &["Roboto Flex", "Roboto", "Noto Sans"],
    ),
    (GenericFamily::Serif, &["Noto Serif"]),
    (GenericFamily::Monospace, &["monospace"]),
    (GenericFamily::Cursive, &["Dancing Script"]),
    (GenericFamily::Fantasy, &["Noto Serif"]),
    (
        GenericFamily::SystemUi,
        &["Roboto Flex", "Roboto", "Noto Sans"],
    ),
    (GenericFamily::Emoji, &["Noto Color Emoji"]),
    (GenericFamily::Math, &["Noto Sans Math", "Noto Sans"]),
];

#[derive(Debug)]
pub(crate) struct Backend {
    locale_fallback: Box<[(Language, FamilyIndex)]>,
    script_fallback: Box<[(Script, FamilyIndex)]>,
}

pub(crate) fn load() -> io::Result<SystemFonts> {
    let android_root = std::env::var("ANDROID_ROOT").unwrap_or_else(|_| "/system".to_string());
    let android_root = Path::new(&android_root);
    let mut faces = Vec::new();
    scan_path(&android_root.join("fonts"), 8, 0, &mut faces);
    let xml = std::fs::read_to_string(android_root.join("etc/fonts.xml"));
    Ok(Backend::catalog(faces, xml.as_deref().ok()))
}

fn scan_path(path: &Path, max_depth: u32, depth: u32, faces: &mut Vec<DiscoveredFace>) {
    if path.is_dir() {
        if depth > max_depth {
            return;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            scan_path(&entry.path(), max_depth, depth + 1, faces);
        }
    } else {
        scan::scan_file(path, faces);
    }
}

impl Backend {
    fn catalog(mut faces: Vec<DiscoveredFace>, xml: Option<&str>) -> SystemFonts {
        let mut postscript_names = Vec::new();
        for face in &mut faces {
            postscript_names.push((
                std::mem::take(&mut face.postscript_name),
                face.family.clone(),
            ));
        }
        let mut generics = Vec::new();
        for &(generic, names) in DEFAULT_GENERIC_FAMILIES {
            for &name in names {
                generics.push((generic, name.to_owned()));
            }
        }

        let mut name_map = SystemFonts::from_discovery(Discovery {
            families: DiscoveredFamilies::Eager(faces),
            generics,
            ..Discovery::default()
        });
        let postscript_names: HashMap<_, _> = postscript_names
            .into_iter()
            .filter_map(|(name, family)| Some((name, name_map.family_index(&family)?)))
            .collect();
        let mut locale_fallback = vec![];
        let mut script_fallback = vec![];

        // Try to get generic info from fonts.xml
        if let Some(s) = xml
            && let Ok(doc) = Document::parse(s)
        {
            let root = doc.root_element();
            if root.tag_name().name() == "familyset"
                || root
                    .attribute("version")
                    .is_some_and(|v| usize::from_str(v).is_ok_and(|x| x >= 21))
            {
                for child in root.children() {
                    match child.tag_name().name() {
                        "alias" => {
                            if let Some((name, to)) =
                                child.attribute("name").zip(child.attribute("to"))
                            {
                                if child.attribute("weight").is_some() {
                                    // weight aliases are an Android quirk and are not in­
                                    // teresting for use cases other than Android legacy.
                                    continue;
                                }
                                let to_n = name_map.get_or_insert(to);
                                name_map.add_alias(to_n, name);
                            }
                        }
                        "family" => {
                            if let Some(name) = child.attribute("name") {
                                let _id = name_map.get_or_insert(name);
                                for _child in child.children() {
                                    // TODO: map using postScriptName when available other­
                                    //       wise use the file name, and perhaps if necess­
                                    //       ary (e.g. if it's a collection), do something
                                    //       smarter, or something dumb that meets expecta­
                                    //       tions on Android.
                                }
                            } else if let Some(langs) = child
                                .attribute("lang")
                                .map(|s| s.split(',').collect::<Vec<&str>>())
                            {
                                let (_has_for, hasnt_for): (Vec<Node<'_, '_>>, Vec<Node<'_, '_>>) =
                                    child
                                        .children()
                                        .partition(|c| c.attribute("fallbackFor").is_some());
                                {
                                    // general fallback families
                                    let (ps_named, _ps_unnamed): (
                                        Vec<Node<'_, '_>>,
                                        Vec<Node<'_, '_>>,
                                    ) = hasnt_for
                                        .iter()
                                        .partition(|c| c.attribute("postScriptName").is_some());

                                    if let Some(family) = ps_named.iter().find_map(|x| {
                                        postscript_names.get(x.attribute("postScriptName").unwrap())
                                    }) {
                                        for lang in langs {
                                            if let Some(scr) = lang.strip_prefix("und-") {
                                                // Undefined lang for script-only fallbacks
                                                script_fallback.push((
                                                    scr.parse().unwrap_or(Script::UNKNOWN),
                                                    *family,
                                                ));
                                            } else if let Ok(locale) = Language::parse(lang) {
                                                if let Some(scr) = locale
                                                    .script()
                                                    .and_then(|s| s.parse::<Script>().ok())
                                                {
                                                    // Also fallback for the script on its own
                                                    script_fallback.push((scr, *family));
                                                    if Script::from_bytes(*b"Hant") == scr {
                                                        // This works around ambiguous han char­
                                                        // acters going unmapped with current
                                                        // fallback code. This should be done in
                                                        // a locale-dependent manner, since that
                                                        // is the norm.
                                                        script_fallback.push((
                                                            Script::from_bytes(*b"Hani"),
                                                            *family,
                                                        ));
                                                    }
                                                }
                                                locale_fallback.push((locale, *family));
                                            }
                                        }
                                    }

                                    // TODO: handle mapping to family names from file names
                                    //       when postScriptName is unavailable.
                                }

                                // family-specific fallback families, currently unimplemented
                                // because it requires a GenericFamily to be plumbed through
                                // the `RangedStyle` `font_stack` from `resolve` where it is
                                // currently thrown away.
                                {}
                            }
                            // TODO: interpret variant="compact" without fallbackFor as a
                            //       fallback for system-ui, as falling back to a
                            //       variant="elegant" for system-ui can mess up a layout
                            //       in some scripts.
                        }
                        _ => {}
                    }
                }
            }
        }

        name_map.backend = Some(Self {
            locale_fallback: locale_fallback.into(),
            script_fallback: script_fallback.into(),
        });
        name_map
    }

    pub(crate) fn faces(&self, _family_name: &str) -> Vec<Face> {
        Vec::new()
    }

    pub(crate) fn fallback(
        &self,
        catalog: &SystemFonts,
        script: Script,
        language: Option<Language>,
    ) -> Option<FamilyIndex> {
        language
            .and_then(|locale| {
                self.locale_fallback
                    .iter()
                    .find(|(other, _)| locale == *other)
                    .map(|(_, fid)| *fid)
            })
            .or_else(|| {
                self.script_fallback
                    .iter()
                    .find(|(s, _)| script == *s)
                    .map(|(_, fid)| *fid)
            })
            .or_else(|| {
                catalog
                    .generic_families(GenericFamily::SansSerif)
                    .first()
                    .copied()
            })
    }

    pub(crate) fn fallback_for_text(
        &self,
        _text: &str,
        _language: Option<Language>,
    ) -> Option<String> {
        None
    }
}

impl SystemFonts {
    fn get_or_insert(&mut self, name: &str) -> FamilyIndex {
        if let Some(index) = self.family_index(name) {
            return index;
        }
        let index = FamilyIndex(self.families.len());
        self.families.push(Family {
            name: name.to_owned(),
            aliases: Vec::new(),
            faces: Vec::new().into(),
        });
        self.names
            .insert(NameKey(UniCase::new(name.to_owned())), index);
        index
    }

    fn add_alias(&mut self, index: FamilyIndex, name: &str) {
        if self.family_index(name).is_none() {
            self.names
                .insert(NameKey(UniCase::new(name.to_owned())), index);
            self.families[index.0].aliases.push(name.to_owned());
        }
    }
}
