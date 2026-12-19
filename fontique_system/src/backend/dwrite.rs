// Copyright 2024 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(unsafe_code, reason = "DirectWrite bindings require unsafe FFI calls.")]

use super::{DiscoveredFamilies, DiscoveredFamily, Discovery};
use crate::{Face, FamilyIndex, GenericFamily, Language, Script, SystemFonts, script};
use std::io;
use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows::Win32::Foundation::STATUS_NOT_FOUND;
use windows::{
    Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT_REGULAR, DWRITE_READING_DIRECTION,
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWriteCreateFactory, IDWriteFactory,
        IDWriteFactory2, IDWriteFont, IDWriteFontCollection, IDWriteFontFace, IDWriteFontFallback,
        IDWriteFontFamily, IDWriteFontFile, IDWriteLocalFontFileLoader, IDWriteNumberSubstitution,
        IDWriteTextAnalysisSource, IDWriteTextAnalysisSource_Impl,
    },
    core::{Interface, OutRef, PCWSTR, implement},
};

const DEFAULT_GENERIC_FAMILIES: &[(GenericFamily, &[&str])] = &[
    (GenericFamily::Serif, &["Times New Roman"]),
    (GenericFamily::SansSerif, &["Arial"]),
    (GenericFamily::Monospace, &["Consolas"]),
    (GenericFamily::Cursive, &["Comic Sans MS"]),
    (GenericFamily::Fantasy, &["Impact"]),
    (GenericFamily::SystemUi, &["Segoe UI"]),
    (GenericFamily::Emoji, &["Segoe UI Emoji"]),
    (GenericFamily::Math, &["Cambria Math"]),
    (GenericFamily::FangSong, &["FangSong"]),
];

#[derive(Debug)]
pub(crate) struct Backend {
    collection: IDWriteFontCollection,
    fallback: Option<IDWriteFontFallback>,
}

pub(crate) fn discover() -> io::Result<Discovery> {
    let dwrite_fonts = Backend::new(false).map_err(io::Error::other)?;
    let mut families = Vec::new();
    for family in dwrite_fonts.families() {
        if let Some(names) = family.names() {
            let mut names = names.into_iter();
            let Some(name) = names.next() else {
                continue;
            };
            families.push(DiscoveredFamily {
                name,
                aliases: names.collect(),
            });
        }
    }
    let mut generics = Vec::new();
    for &(generic, names) in DEFAULT_GENERIC_FAMILIES {
        for &name in names {
            generics.push((generic, name.to_owned()));
        }
    }
    Ok(Discovery {
        families: DiscoveredFamilies::Lazy(families),
        generics,
        deduplicate_generics: false,
        backend: Some(dwrite_fonts),
    })
}

impl Backend {
    pub(crate) fn faces(&self, family_name: &str) -> Vec<Face> {
        let mut faces = Vec::new();
        if let Some(family) = self.family_by_name(family_name) {
            for font in family.fonts() {
                if let Some(path) = font.file_path() {
                    let face = Face {
                        path,
                        index: font.index(),
                        attributes: None,
                    };
                    if !faces.contains(&face) {
                        faces.push(face);
                    }
                }
            }
        }
        faces
    }

    pub(crate) fn fallback(
        &self,
        catalog: &SystemFonts,
        script: Script,
        language: Option<Language>,
    ) -> Option<FamilyIndex> {
        // DirectWrite does not have a function to get the default font for a script and locale pair
        // so here we provide a sample of the intended script instead.
        let family_name = self.fallback_for_text(script::sample(script)?, language)?;
        catalog.family_index(&family_name)
    }

    pub(crate) fn fallback_for_text(
        &self,
        text: &str,
        language: Option<Language>,
    ) -> Option<String> {
        let locale = language.as_ref().map(Language::as_str);
        self.family_name_for_text(text, locale)
    }

    fn new(update: bool) -> windows_core::Result<Self> {
        unsafe {
            let factory = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection: Option<IDWriteFontCollection> = None;
            factory.GetSystemFontCollection(&mut collection, update)?;
            let collection = collection.ok_or_else(|| {
                windows_core::Error::new(STATUS_NOT_FOUND.to_hresult(), "no collection")
            })?;
            let fallback = factory
                .cast::<IDWriteFactory2>()
                .and_then(|f| f.GetSystemFontFallback())
                .ok();
            Ok(Self {
                collection,
                fallback,
            })
        }
    }

    fn get(&self, index: u32) -> Option<DWriteFontFamily> {
        unsafe {
            self.collection
                .GetFontFamily(index)
                .ok()
                .map(DWriteFontFamily)
        }
    }

    fn family_by_name(&self, name: &str) -> Option<DWriteFontFamily> {
        let mut index = 0;
        #[expect(
            clippy::default_trait_access,
            reason = "The type this resolves to doesn't seem to be nameable."
        )]
        // The documentation for `FindFamilyName` seems to be:
        // https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/Graphics/DirectWrite/trait.IDWriteFontCollection_Impl.html#tymethod.FindFamilyName
        // And we need a value of type BOOL, which you'll notice is allegedly not actually public (i.e. it has no link).
        let mut exists = Default::default();
        let mut name_buf = smallvec::SmallVec::<[u16; 128]>::default();
        name_buf.extend(name.encode_utf16());
        name_buf.push(0);
        unsafe {
            self.collection
                .FindFamilyName(PCWSTR::from_raw(name_buf.as_ptr()), &mut index, &mut exists)
                .ok()?;
        }
        self.get(index)
    }

    fn families(&self) -> impl Iterator<Item = DWriteFontFamily> {
        let this = self.collection.clone();
        unsafe {
            let count = this.GetFontFamilyCount();
            (0..count).filter_map(move |index| this.GetFontFamily(index).ok().map(DWriteFontFamily))
        }
    }

    fn family_name_for_text(&self, text: &str, locale: Option<&str>) -> Option<String> {
        let mut map_buf = smallvec::SmallVec::<[u16; 128]>::default();
        map_buf.extend(text.encode_utf16());
        let text_len = map_buf.len();
        if let Some(locale) = locale {
            map_buf.extend(locale.encode_utf16());
        }
        map_buf.push(0);
        let (text, locale) = map_buf.split_at(text_len);
        let source: IDWriteTextAnalysisSource = TextSource { text, locale }.into();
        unsafe {
            let mut cur_offset = 0;
            while cur_offset < text_len {
                if let Some(fallback) = self.fallback.as_ref() {
                    let mut mapped_len = 0;
                    let mut mapped_font = None;
                    if fallback
                        .MapCharacters(
                            &source,
                            cur_offset as u32,
                            (text_len - cur_offset) as u32,
                            &self.collection,
                            None,
                            DWRITE_FONT_WEIGHT_REGULAR,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            &mut mapped_len,
                            &mut mapped_font,
                            &mut 1.0,
                        )
                        .is_ok()
                        && let Some(font) = mapped_font
                    {
                        let family = font.GetFontFamily().ok()?;
                        let names = family.GetFamilyNames().ok()?;
                        let name_len = names.GetStringLength(0).ok()? as usize;
                        let mut name_buf = smallvec::SmallVec::<[u16; 128]>::default();
                        name_buf.resize(name_len + 1, 0);
                        names.GetString(0, &mut name_buf).ok()?;
                        name_buf.pop();
                        return Some(String::from_utf16_lossy(&name_buf));
                    }
                }
                cur_offset += 1;
            }
        }
        None
    }
}

#[derive(Clone)]
struct DWriteFontFamily(IDWriteFontFamily);

impl DWriteFontFamily {
    fn names(&self) -> Option<Vec<String>> {
        let mut names = vec![];
        unsafe {
            let family_names = self.0.GetFamilyNames().ok()?;
            let count = family_names.GetCount();
            let mut buf = vec![];
            for i in 0..count {
                let Ok(len) = family_names.GetStringLength(i) else {
                    continue;
                };
                buf.clear();
                buf.resize(len as usize + 1, 0);
                if family_names.GetString(i, &mut buf).is_err() {
                    continue;
                }
                buf.pop();
                names.push(String::from_utf16_lossy(&buf));
            }
        }
        Some(names)
    }

    fn fonts(&self) -> impl Iterator<Item = DWriteFont> {
        let this = self.0.clone();
        unsafe {
            let count = self.0.GetFontCount();
            (0..count).filter_map(move |index| {
                let font = this.GetFont(index).ok()?;
                // We don't want fonts with simulations
                if font.GetSimulations().0 != 0 {
                    return None;
                }
                DWriteFont::new(&font)
            })
        }
    }
}

// Note, this is a font face. We don't care about the font.
#[derive(Clone)]
struct DWriteFont(IDWriteFontFace);

impl DWriteFont {
    fn new(font: &IDWriteFont) -> Option<Self> {
        unsafe { Some(Self(font.CreateFontFace().ok()?)) }
    }

    fn file_path(&self) -> Option<PathBuf> {
        unsafe {
            // We only care about fonts with a single file.
            let mut file: Option<IDWriteFontFile> = None;
            self.0.GetFiles(&mut 1, Some(&mut file)).ok()?;
            let file = file?;
            // Now the ugly stuff...
            let mut ref_key: *mut c_void = core::ptr::null_mut();
            let mut ref_key_size: u32 = 0;
            file.GetReferenceKey(&mut ref_key, &mut ref_key_size).ok()?;
            let loader = file.GetLoader().ok()?;
            let local_loader: IDWriteLocalFontFileLoader = loader.cast().ok()?;
            let file_path_len = local_loader
                .GetFilePathLengthFromKey(ref_key, ref_key_size)
                .ok()?;
            let mut file_path_buf = vec![0; file_path_len as usize + 1];
            local_loader
                .GetFilePathFromKey(ref_key, ref_key_size, &mut file_path_buf)
                .ok()?;
            if let Some(&0) = file_path_buf.last() {
                file_path_buf.pop();
            }
            Some(PathBuf::from(OsString::from_wide(&file_path_buf)))
        }
    }

    fn index(&self) -> u32 {
        unsafe { self.0.GetIndex() }
    }
}

#[implement(IDWriteTextAnalysisSource)]
struct TextSource<'a> {
    text: &'a [u16],
    locale: &'a [u16],
}

impl IDWriteTextAnalysisSource_Impl for TextSource_Impl<'_> {
    fn GetLocaleName(
        &self,
        textposition: u32,
        textlength: *mut u32,
        localename: *mut *mut u16,
    ) -> windows::core::Result<()> {
        unsafe {
            *textlength = (self.text.len() as u32).saturating_sub(textposition);
            *localename = core::mem::transmute::<*const u16, *mut u16>(self.locale.as_ptr());
        }
        Ok(())
    }

    fn GetNumberSubstitution(
        &self,
        textposition: u32,
        textlength: *mut u32,
        numbersubstitution: OutRef<'_, IDWriteNumberSubstitution>,
    ) -> windows::core::Result<()> {
        numbersubstitution.write(None)?;
        unsafe {
            *textlength = (self.text.len() as u32).saturating_sub(textposition);
        }
        Ok(())
    }

    fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    }

    fn GetTextAtPosition(
        &self,
        textposition: u32,
        textstring: *mut *mut u16,
        textlength: *mut u32,
    ) -> windows::core::Result<()> {
        unsafe {
            let text = self.text.get(textposition as usize..).unwrap_or_default();
            *textlength = text.len() as _;
            *textstring = core::mem::transmute::<*const u16, *mut u16>(text.as_ptr());
        }
        Ok(())
    }

    fn GetTextBeforePosition(
        &self,
        textposition: u32,
        textstring: *mut *mut u16,
        textlength: *mut u32,
    ) -> windows::core::Result<()> {
        unsafe {
            let text = self.text.get(..textposition as usize).unwrap_or_default();
            *textlength = text.len() as _;
            *textstring = core::mem::transmute::<*const u16, *mut u16>(text.as_ptr());
        }
        Ok(())
    }
}
