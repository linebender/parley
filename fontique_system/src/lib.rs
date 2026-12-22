// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! System font discovery and fallback.

use hashbrown::{Equivalent, HashMap, hash_map::EntryRef};
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;
use unicase::UniCase;

pub use parlance::{FontStyle, FontWeight, FontWidth, GenericFamily, Language, Script};

mod backend;
#[cfg_attr(
    not(target_vendor = "apple"),
    allow(dead_code, reason = "Used by file-scanning backends.")
)]
mod scan;
#[cfg_attr(
    not(any(
        target_vendor = "apple",
        target_os = "windows",
        all(
            any(
                target_os = "linux",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd",
                target_os = "dragonfly",
            ),
            not(target_env = "ohos"),
        ),
    )),
    allow(dead_code, reason = "Used by sample-based fallback backends.")
)]
mod script;

#[cfg(test)]
mod tests;

/// Family index within a [`SystemFonts`] catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FamilyIndex(usize);

impl FamilyIndex {
    /// Zero-based index.
    pub fn to_usize(self) -> usize {
        self.0
    }
}

/// Platform-reported style attributes for a [`Face`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct FaceAttributes {
    /// Font width.
    pub width: Option<FontWidth>,
    /// Font style.
    pub style: Option<FontStyle>,
    /// Font weight.
    pub weight: Option<FontWeight>,
}

/// Installed font face.
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct Face {
    /// Font file path.
    pub path: PathBuf,
    /// Face index within the file.
    pub index: u32,
    /// Platform-reported style attributes.
    pub attributes: Option<FaceAttributes>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct NameKey(UniCase<String>);

impl Equivalent<NameKey> for UniCase<&str> {
    fn equivalent(&self, key: &NameKey) -> bool {
        *self == key.0
    }
}

#[derive(Debug)]
struct Family {
    name: String,
    aliases: Vec<String>,
    faces: OnceLock<Vec<Face>>,
}

/// Snapshot of installed system font families.
#[derive(Debug)]
pub struct SystemFonts {
    families: Vec<Family>,
    names: HashMap<NameKey, FamilyIndex>,
    generics: [Vec<FamilyIndex>; GenericFamily::MAX_VALUE as usize + 1],
    backend: Option<backend::Backend>,
}

impl SystemFonts {
    /// Discover installed fonts.
    pub fn new() -> io::Result<Self> {
        backend::load()
    }

    /// Number of families.
    pub fn len(&self) -> usize {
        self.families.len()
    }

    /// Returns `true` if there are no families.
    pub fn is_empty(&self) -> bool {
        self.families.is_empty()
    }

    /// Family at `position`, if in bounds.
    pub fn family_at(&self, position: usize) -> Option<FamilyIndex> {
        (position < self.families.len()).then_some(FamilyIndex(position))
    }

    /// Primary name for each family.
    pub fn families(&self) -> impl ExactSizeIterator<Item = (FamilyIndex, &str)> + Clone {
        self.families
            .iter()
            .enumerate()
            .map(|(i, family)| (FamilyIndex(i), family.name.as_str()))
    }

    /// Look up a family by name or alias (Unicode case-folded).
    pub fn family_index(&self, name: &str) -> Option<FamilyIndex> {
        self.names.get(&UniCase::new(name)).copied()
    }

    /// Primary name of `family`.
    pub fn family_name(&self, family: FamilyIndex) -> Option<&str> {
        Some(&self.families.get(family.0)?.name)
    }

    /// Aliases for `family`.
    pub fn aliases(&self, family: FamilyIndex) -> &[String] {
        self.families.get(family.0).map_or(&[], |f| &f.aliases)
    }

    /// Faces in `family`.
    pub fn faces(&self, family: FamilyIndex) -> &[Face] {
        self.faces_with(family, |name| {
            self.backend
                .as_ref()
                .map_or_else(Vec::new, |backend| backend.faces(name))
        })
    }

    fn faces_with(&self, family: FamilyIndex, load: impl FnOnce(&str) -> Vec<Face>) -> &[Face] {
        let Some(family) = self.families.get(family.0) else {
            return &[];
        };
        family.faces.get_or_init(|| load(&family.name))
    }

    /// Families for a generic, in preference order.
    pub fn generic_families(&self, generic: GenericFamily) -> &[FamilyIndex] {
        &self.generics[generic as usize]
    }

    /// Fill `out` with fallback families for `script` and `language`.
    pub fn fallback_families(
        &self,
        script: Script,
        language: Option<Language>,
        out: &mut Vec<FamilyIndex>,
    ) {
        out.clear();
        if let Some(backend) = &self.backend {
            out.extend(backend.fallback(self, script, language));
        }
    }

    /// Platform fallback family for `text`, if supported.
    pub fn fallback_for_text(&self, text: &str, language: Option<Language>) -> Option<FamilyIndex> {
        if text.is_empty() {
            return None;
        }
        let backend = self.backend.as_ref()?;
        self.family_index(&backend.fallback_for_text(text, language)?)
    }

    fn from_discovery(discovery: backend::Discovery) -> Self {
        let mut names = HashMap::new();
        let mut families: Vec<Family> = match discovery.families {
            backend::DiscoveredFamilies::Eager(entries) => {
                let mut grouped: Vec<(String, Vec<String>, Vec<Face>)> = Vec::new();
                for entry in entries {
                    let id = *names
                        .entry(NameKey(UniCase::new(entry.family)))
                        .or_insert_with_key(|key| {
                            let id = FamilyIndex(grouped.len());
                            grouped.push((key.0.as_ref().to_owned(), Vec::new(), Vec::new()));
                            id
                        });
                    let (_, aliases, faces) = &mut grouped[id.0];
                    aliases.extend(entry.aliases);
                    if !faces.contains(&entry.face) {
                        faces.push(entry.face);
                    }
                }
                grouped
                    .into_iter()
                    .map(|(name, aliases, faces)| Family {
                        name,
                        aliases,
                        faces: OnceLock::from(faces),
                    })
                    .collect()
            }
            backend::DiscoveredFamilies::Lazy(entries) => {
                let mut families = Vec::new();
                for entry in entries {
                    let id = *names
                        .entry(NameKey(UniCase::new(entry.name)))
                        .or_insert_with_key(|key| {
                            let id = FamilyIndex(families.len());
                            families.push(Family {
                                name: key.0.as_ref().to_owned(),
                                aliases: Vec::new(),
                                faces: OnceLock::new(),
                            });
                            id
                        });
                    families[id.0].aliases.extend(entry.aliases);
                }
                families
            }
        };
        // Insert aliases after primary names so aliases never shadow a primary name.
        for (i, family) in families.iter_mut().enumerate() {
            family.aliases.retain(|alias| {
                if let EntryRef::Vacant(slot) = names.entry_ref(&UniCase::new(alias.as_str())) {
                    slot.insert_with_key(NameKey(UniCase::new(alias.clone())), FamilyIndex(i));
                    true
                } else {
                    false
                }
            });
        }
        let mut generics = std::array::from_fn(|_| Vec::new());
        for (generic, name) in discovery.generics {
            if let Some(&idx) = names.get(&UniCase::new(name.as_str())) {
                let list = &mut generics[generic as usize];
                if !discovery.deduplicate_generics || !list.contains(&idx) {
                    list.push(idx);
                }
            }
        }
        Self {
            families,
            names,
            generics,
            backend: discovery.backend,
        }
    }
}
