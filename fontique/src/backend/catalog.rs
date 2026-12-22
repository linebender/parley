// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use super::{
    FallbackKey, FamilyId, FamilyInfo, FamilyNameMap, FontInfo, GenericFamily, GenericFamilyMap,
    SourcePathMap,
};
use crate::SourceCache;
use alloc::{sync::Arc, vec::Vec};
use fontique_system::{Face, FamilyIndex, SystemFonts as Catalog};
use hashbrown::HashMap;
use read_fonts::FontRef;

#[derive(Default)]
pub(crate) struct SystemFonts {
    pub(crate) name_map: Arc<FamilyNameMap>,
    pub(crate) generic_families: Arc<GenericFamilyMap>,
    catalog: Option<Catalog>,
    sources: SourcePathMap,
    families: HashMap<FamilyId, Option<FamilyInfo>>,
    fallback: Vec<FamilyIndex>,
}

impl SystemFonts {
    pub(crate) fn new() -> Self {
        let Ok(catalog) = Catalog::new() else {
            return Self::default();
        };
        let mut name_map = FamilyNameMap::default();
        for (index, name) in catalog.families() {
            let id = name_map.get_or_insert(name).id();
            for alias in catalog.aliases(index) {
                name_map.add_alias(id, alias);
            }
        }
        let mut generic_families = GenericFamilyMap::default();
        for &generic in GenericFamily::all() {
            let ids = catalog
                .generic_families(generic)
                .iter()
                .filter_map(|&index| catalog.family_name(index))
                .filter_map(|name| name_map.get(name))
                .map(FamilyId::from);
            generic_families.set(generic, ids);
        }
        Self {
            name_map: Arc::new(name_map),
            generic_families: Arc::new(generic_families),
            catalog: Some(catalog),
            ..Self::default()
        }
    }

    pub(crate) fn family(&mut self, id: FamilyId) -> Option<FamilyInfo> {
        let name = self.name_map.get_by_id(id)?;
        let catalog = self.catalog.as_ref()?;
        let family = self.families.entry(id).or_insert_with(|| {
            let index = catalog.family_index(name.name())?;
            // Avoid remapping TTCs without keeping files mapped.
            let mut files = SourceCache::default();
            let fonts = catalog
                .faces(index)
                .iter()
                .filter_map(|face| load_face(face, &mut self.sources, &mut files));
            let family = FamilyInfo::new(name.clone(), fonts);
            (!family.fonts().is_empty()).then_some(family)
        });
        family.clone()
    }

    pub(crate) fn fallback(&mut self, key: impl Into<FallbackKey>) -> Option<FamilyId> {
        let catalog = self.catalog.as_ref()?;
        let key = key.into();
        catalog.fallback_families(key.script(), key.locale(), &mut self.fallback);
        let name = catalog.family_name(*self.fallback.first()?)?;
        self.name_map.get(name).map(FamilyId::from)
    }
}

fn load_face(
    face: &Face,
    sources: &mut SourcePathMap,
    files: &mut SourceCache,
) -> Option<FontInfo> {
    let source = sources.get_or_insert(&face.path);
    let data = files.get(&source)?;
    let font = FontRef::from_index(data.as_ref(), face.index).ok()?;
    let mut info = FontInfo::from_font_ref(&font, source, face.index)?;
    if let Some(attributes) = face.attributes {
        info.maybe_override_attributes(
            attributes.width.unwrap_or_default(),
            attributes.style.unwrap_or_default(),
            attributes.weight.unwrap_or_default(),
        );
    }
    Some(info)
}

#[test]
fn names_and_generics_resolve_to_the_catalog_families() {
    let system = SystemFonts::new();
    let Some(catalog) = system.catalog.as_ref() else {
        return;
    };
    let names = &system.name_map;
    assert_eq!(names.ids().count(), catalog.len());
    for (index, name) in catalog.families() {
        let id = names.get(name).unwrap().id();
        assert_eq!(names.get_by_id(id).unwrap().name(), name);
        for alias in catalog.aliases(index) {
            assert_eq!(names.get(alias).unwrap().id(), id);
        }
    }
    for &generic in GenericFamily::all() {
        let actual = system
            .generic_families
            .get(generic)
            .iter()
            .map(|&id| names.get_by_id(id).unwrap().name());
        let expected = catalog
            .generic_families(generic)
            .iter()
            .map(|&index| catalog.family_name(index).unwrap());
        assert!(actual.eq(expected), "{generic}");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use alloc::vec::Vec;
    use std::thread;

    use crate::{Collection, FallbackKey, Language, Script};

    #[test]
    fn separate_collections_have_disjoint_system_family_ids() {
        let mut first = Collection::default();
        let mut second = Collection::default();
        let a = first.family_id("Helvetica").unwrap();
        let b = second.family_id("Helvetica").unwrap();
        assert_ne!(a, b);
        assert_eq!(first.family_name(b), None);
        assert_eq!(second.family_name(a), None);
        assert!(first.family(b).is_none());
    }

    #[test]
    fn clones_share_family_metadata() {
        let mut collection = Collection::default();
        let id = collection.family_id("Helvetica").unwrap();
        let mut other = collection.clone();
        let handle = thread::spawn(move || other.family(id).unwrap());
        let family = collection.family(id).unwrap();
        let shared = handle.join().unwrap();
        assert!(!family.fonts().is_empty());
        assert!(core::ptr::eq(family.fonts(), shared.fonts()));
    }

    #[test]
    fn han_fallback_returns_only_the_first_available_family() {
        let mut collection = Collection::default();
        let han = Script::from_bytes(*b"Hani");
        for (locale, expected) in [
            (None, "Heiti SC"),
            (Some("zh-TW"), "Heiti SC"),
            (Some("ja"), "Hiragino Sans"),
            (Some("ko"), "Apple SD Gothic Neo"),
        ] {
            let language = locale.map(|tag| Language::parse(tag).unwrap());
            let key = FallbackKey::new(han, language.as_ref());
            let families: Vec<_> = collection.fallback_families(key).collect();
            assert_eq!(
                families,
                [collection.family_id(expected).unwrap()],
                "{locale:?}"
            );
        }
    }
}
