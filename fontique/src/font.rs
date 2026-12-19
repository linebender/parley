// Copyright 2024 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Model for a font.

use crate::{AtomicCounter, CharmapIndex, UnicodeRangeSet};
use core::sync::atomic::Ordering;

use super::source::{SourceId, SourceInfo, SourceKind};
use super::{Blob, source_cache::SourceCache};
use crate::{FontStyle, FontWeight, FontWidth};
use parlance::Synthesis;
use read_fonts::{FontRef, TableProvider as _, types::Tag};
use smallvec::SmallVec;

type AxisVec = SmallVec<[AxisInfo; 1]>;

/// Unique identifier for a font.
///
/// Every [`FontInfo`] is given one when it is created, and keeps it when it is cloned or has
/// overrides applied, so an identifier names the same font in every copy of a collection.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct FontId(u64);

impl FontId {
    fn new() -> Self {
        static ID_COUNTER: AtomicCounter = AtomicCounter::new(1);
        #[allow(clippy::useless_conversion, reason = "Not useless on 32-bit platforms")]
        Self(ID_COUNTER.fetch_add(1, Ordering::Relaxed).into())
    }

    /// Returns the underlying integer value.
    pub fn to_u64(self) -> u64 {
        self.0
    }
}

/// Representation of a single font in a family.
#[derive(Clone, Debug)]
pub struct FontInfo {
    id: FontId,
    source: SourceInfo,
    index: u32,
    width: FontWidth,
    style: FontStyle,
    weight: FontWeight,
    axes: AxisVec,
    attr_axes: u8,
    charmap_index: CharmapIndex,
    unicode_range: Option<UnicodeRangeSet>,
}

impl FontInfo {
    /// Creates a new font object from the given source and index.
    pub fn from_source(source: SourceInfo, index: u32) -> Option<Self> {
        match &source.kind {
            #[cfg(feature = "std")]
            SourceKind::Path(path) => {
                let file = std::fs::File::open(&**path).ok()?;
                let mapped = unsafe { memmap2::Mmap::map(&file).ok()? };
                let font = FontRef::from_index(&mapped, index).ok()?;
                Self::from_font_ref(&font, source.clone(), index)
            }
            SourceKind::Memory(memory) => {
                let font = FontRef::from_index(memory.as_ref(), index).ok()?;
                Self::from_font_ref(&font, source.clone(), index)
            }
            SourceKind::Deferred => None,
        }
    }

    /// Returns the unique identifier for the font.
    pub fn id(&self) -> FontId {
        self.id
    }

    /// Returns an object describing how to locate the data containing this
    /// font.
    pub fn source(&self) -> &SourceInfo {
        &self.source
    }

    /// Returns the index of the font in a collection.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// Attempts to load the font, optionally from a source cache.
    pub fn load(&self, source_cache: Option<&mut SourceCache>) -> Option<Blob<u8>> {
        if let Some(source_cache) = source_cache {
            source_cache.get(&self.source)
        } else {
            match &self.source.kind {
                SourceKind::Memory(blob) => Some(blob.clone()),
                #[cfg(feature = "std")]
                SourceKind::Path(path) => super::source_cache::load_blob(path),
                SourceKind::Deferred => None,
            }
        }
    }

    /// Returns the visual width of the font-- a relative change from the normal
    /// aspect ratio, typically in the range `0.5` to `2.0`.
    pub fn width(&self) -> FontWidth {
        self.width
    }

    /// Returns the visual style or 'slope' of the font.
    pub fn style(&self) -> FontStyle {
        self.style
    }

    /// Returns the visual weight class of the font, typically on a scale
    /// from `1.0` to `1000.0`.
    pub fn weight(&self) -> FontWeight {
        self.weight
    }

    /// Returns synthesis suggestions for this font with the given attributes.
    pub fn synthesis(&self, width: FontWidth, style: FontStyle, weight: FontWeight) -> Synthesis {
        let mut synth = Synthesis::default();
        // A variable font is shaped at its axis defaults unless we set the axes,
        // and those defaults don't need to match the font's declared attributes.
        //
        // Imagine a caller requests weight 400, but the `wght` axis defaults to
        // 100. Unless we synthesize `wght=400`, shaping will use weight 100. So,
        // when the axis default and requested weight are not the same, synthesize
        // the requested weight for correct shaping.
        //
        // The font's declared attributes and the axis defaults can differ when:
        // 1. A `FontInfoOverride` overrides the width, style, or weight.
        // 2. A non-conformant font specifies different values in its OS/2 and `fvar` tables.
        //      - See: <https://learn.microsoft.com/en-us/typography/opentype/spec/dvaraxistag_wght#additional-information>
        if let Some(width_axis) = self.axes.iter().find(|axis| axis.tag == Tag::new(b"wdth"))
            && width_axis.default != width.percentage()
        {
            synth = synth.with_width(width.percentage());
        }
        if let Some(weight_axis) = self.axes.iter().find(|axis| axis.tag == Tag::new(b"wght")) {
            if weight_axis.default != weight.value() {
                synth = synth.with_weight(weight.value());
            }
        } else if weight.value() > self.weight.value() + 200.0 {
            synth = synth.with_embolden(true);
        }
        // A positive `slnt` slants counter-clockwise, whereas positive CSS obliques slant
        // clockwise. Hence, we need to negate angles for `slnt`.
        match style {
            FontStyle::Normal => {}
            FontStyle::Italic => {
                if self.has_italic_axis() {
                    synth = synth.with_italic();
                } else if self.has_slant_axis() {
                    synth = synth.with_slant(-14.0);
                } else if self.style == FontStyle::Normal {
                    synth = synth.with_skew(14);
                }
            }
            FontStyle::Oblique(angle) => {
                let degrees = angle.unwrap_or(14.0);
                if self.has_slant_axis() {
                    synth = synth.with_slant(-degrees);
                } else if self.has_italic_axis() && degrees > 0. {
                    synth = synth.with_italic();
                } else if self.style == FontStyle::Normal {
                    synth = synth.with_skew(degrees as i8);
                }
            }
        }
        synth
    }

    /// Returns the variation [axes] for the font.
    ///
    /// [axes]: crate::AxisInfo
    pub fn axes(&self) -> &[AxisInfo] {
        &self.axes
    }

    /// Returns `true` if the font has a `wght` [axis].
    ///
    /// This is a quicker check than scanning the [axes].
    ///
    /// [axes]: Self::axes
    /// [axis]: crate::AxisInfo
    pub fn has_weight_axis(&self) -> bool {
        self.attr_axes & WEIGHT_AXIS != 0
    }

    /// Returns `true` if the font has a `wdth` [axis].
    ///
    /// This is a quicker check than scanning the [axes].
    ///
    /// [axes]: Self::axes
    /// [axis]: crate::AxisInfo
    pub fn has_width_axis(&self) -> bool {
        self.attr_axes & WIDTH_AXIS != 0
    }

    /// Returns `true` if the font has a `slnt` [axis].
    ///
    /// This is a quicker check than scanning the [axes].
    ///
    /// [axes]: Self::axes
    /// [axis]: crate::AxisInfo
    pub fn has_slant_axis(&self) -> bool {
        self.attr_axes & SLANT_AXIS != 0
    }

    /// Returns `true` if the font has an `ital` [axis].
    ///
    /// This is a quicker check than scanning the [axes].
    ///
    /// [axes]: Self::axes
    /// [axis]: crate::AxisInfo
    pub fn has_italic_axis(&self) -> bool {
        self.attr_axes & ITALIC_AXIS != 0
    }

    /// Returns `true` if the font as an `opsz` [axis].
    ///
    /// This is a quicker check than scanning the [axes].
    ///
    /// [axes]: Self::axes
    /// [axis]: crate::AxisInfo
    pub fn has_optical_size_axis(&self) -> bool {
        self.attr_axes & OPTICAL_SIZE_AXIS != 0
    }

    /// Returns the index used for constructing a [Charmap] for this font.
    ///
    /// [Charmap]: crate::Charmap
    pub fn charmap_index(&self) -> CharmapIndex {
        self.charmap_index
    }

    /// Returns the codepoints the font may be used for.
    ///
    /// See [`FontInfoOverride::unicode_range`].
    pub fn unicode_range(&self) -> Option<&UnicodeRangeSet> {
        self.unicode_range.as_ref()
    }
}

impl FontInfo {
    pub(crate) fn from_font_ref(
        font: &FontRef<'_>,
        source: SourceInfo,
        index: u32,
    ) -> Option<Self> {
        // It's probably not useful to retain fonts that don't have
        // a valid cmap so just bail here if we fail.
        let charmap_index = CharmapIndex::new(font)?;
        // Nor fonts without an em to scale their glyphs by: an Apple bitmap
        // font has `bhed` in place of `head` (macOS's GB18030 Bitmap is one)
        // and no outlines, so text asking for it should fall back to a font
        // that can be drawn. OTS rejects such fonts too.
        if font.head().map_or(true, |head| head.units_per_em() == 0) {
            return None;
        }
        let (width, style, weight) = read_attributes(font);
        let (axes, attr_axes) = if let Ok(fvar_axes) = font.fvar().and_then(|fvar| fvar.axes()) {
            let mut axes = SmallVec::<[AxisInfo; 1]>::with_capacity(fvar_axes.len());
            let mut attrs_axes = 0_u8;
            for fvar_axis in fvar_axes {
                let axis = AxisInfo {
                    tag: fvar_axis.axis_tag(),
                    min: fvar_axis.min_value().to_f32(),
                    max: fvar_axis.max_value().to_f32(),
                    default: fvar_axis.default_value().to_f32(),
                };
                axes.push(axis);
                match &axis.tag.to_be_bytes() {
                    b"wght" => attrs_axes |= WEIGHT_AXIS,
                    b"wdth" => attrs_axes |= WIDTH_AXIS,
                    b"slnt" => attrs_axes |= SLANT_AXIS,
                    b"ital" => attrs_axes |= ITALIC_AXIS,
                    b"opsz" => attrs_axes |= OPTICAL_SIZE_AXIS,
                    _ => {}
                }
            }
            (axes, attrs_axes)
        } else {
            (SmallVec::default(), 0)
        };
        Some(Self {
            id: FontId::new(),
            source,
            index,
            width,
            style,
            weight,
            axes,
            attr_axes,
            charmap_index,
            unicode_range: None,
        })
    }

    /// Creates a font whose data is not available yet, see
    /// [`Collection::register_deferred_font`](crate::Collection::register_deferred_font).
    pub(crate) fn deferred(info: &FontInfoOverride<'_>) -> Self {
        // The axis defaults are kept to be applied once the data is supplied.
        let axis = |&(tag, default): &(Tag, f32)| AxisInfo {
            tag,
            default,
            ..Default::default()
        };
        Self {
            id: FontId::new(),
            source: SourceInfo::new(SourceId::new(), SourceKind::Deferred),
            index: 0,
            width: info.width.unwrap_or_default(),
            style: info.style.unwrap_or_default(),
            weight: info.weight.unwrap_or_default(),
            axes: info.axes.unwrap_or(&[]).iter().map(axis).collect(),
            attr_axes: 0,
            charmap_index: CharmapIndex::DEFERRED,
            unicode_range: info.unicode_range.cloned(),
        }
    }

    /// Returns this deferred font with its data, keeping its identifiers and what the font was
    /// registered with.
    pub(crate) fn supply(&self, data: Blob<u8>, index: u32) -> Option<Self> {
        let font = FontRef::from_index(data.as_ref(), index).ok()?;
        let source = SourceInfo::new(self.source.id, SourceKind::Memory(data.clone()));
        let mut supplied = Self::from_font_ref(&font, source, index)?;
        let axes: SmallVec<[_; 1]> = self.axes.iter().map(|a| (a.tag, a.default)).collect();
        supplied.apply_override(&FontInfoOverride {
            family_name: None,
            width: Some(self.width),
            style: Some(self.style),
            weight: Some(self.weight),
            axes: Some(&axes),
            unicode_range: self.unicode_range.as_ref(),
        });
        supplied.id = self.id;
        Some(supplied)
    }

    #[allow(unused)]
    pub(crate) fn maybe_override_attributes(
        &mut self,
        width: FontWidth,
        style: FontStyle,
        weight: FontWeight,
    ) {
        if self.width == FontWidth::default() {
            self.width = width;
        }
        if self.style == FontStyle::default() {
            self.style = style;
        }
        if self.weight == FontWeight::default() {
            self.weight = weight;
        }
    }

    pub(crate) fn apply_override(&mut self, info_override: &FontInfoOverride<'_>) {
        if let Some(width) = info_override.width {
            self.width = width;
        }
        if let Some(style) = info_override.style {
            self.style = style;
        }
        if let Some(weight) = info_override.weight {
            self.weight = weight;
        }
        if let Some(axes) = info_override.axes {
            // This is O(n^2) but no font should have enough axes for that to
            // matter (read-fonts does the same thing)
            for (tag, value) in axes {
                if let Some(axis) = self.axes.iter_mut().find(|axis| axis.tag == *tag) {
                    axis.default = *value;
                }
            }
        }
        if let Some(unicode_range) = info_override.unicode_range {
            self.unicode_range = Some(unicode_range.clone());
        }
    }
}

const WEIGHT_AXIS: u8 = 0x01;
const WIDTH_AXIS: u8 = 0x02;
const SLANT_AXIS: u8 = 0x04;
const ITALIC_AXIS: u8 = 0x08;
const OPTICAL_SIZE_AXIS: u8 = 0x10;

/// An axis of variation for a variable font.
///
/// Instances of this can be obtained from [`FontInfo::axes`].
///
/// These give the [`Tag`] and range of valid values for a given font
/// variation. In `parley`, these values are used to create a
/// `FontVariation`.
///
/// OpenType defines some common axes:
///
/// * [Italic](https://fonts.google.com/knowledge/glossary/italic_axis) or `ital`
/// * [Optical Size](https://fonts.google.com/knowledge/glossary/optical_size_axis) or `opsz`
/// * [Slant](https://fonts.google.com/knowledge/glossary/slant_axis) or `slnt`
/// * [FontWeight](https://fonts.google.com/knowledge/glossary/weight_axis) or `wght`
/// * [Width](https://fonts.google.com/knowledge/glossary/width_axis) or `wdth`
///
/// For a broader explanation of this, see
/// [Axis in Variable Fonts](https://fonts.google.com/knowledge/glossary/axis_in_variable_fonts)
/// from Google Fonts.
#[derive(Copy, Clone, Default, Debug)]
pub struct AxisInfo {
    /// The tag that identifies the axis.
    pub tag: Tag,
    /// The inclusive minimum value of the axis.
    pub min: f32,
    /// The inclusive maximum value of the axis.
    pub max: f32,
    /// The default value of the axis.
    pub default: f32,
}

fn read_attributes(font: &FontRef<'_>) -> (FontWidth, FontStyle, FontWeight) {
    use read_fonts::{
        TableProvider,
        tables::{
            head::{Head, MacStyle},
            os2::{Os2, SelectionFlags},
            post::Post,
        },
    };

    fn width_from_width_class(width_class: u16) -> FontWidth {
        FontWidth::from_ratio(match width_class {
            0..=1 => 0.5,
            2 => 0.625,
            3 => 0.75,
            4 => 0.875,
            5 => 1.0,
            6 => 1.125,
            7 => 1.25,
            8 => 1.5,
            _ => 2.0,
        })
    }

    fn from_os2_post(os2: Os2<'_>, post: Option<Post<'_>>) -> (FontWidth, FontStyle, FontWeight) {
        let width = width_from_width_class(os2.us_width_class());
        // Bits 1 and 9 of the fsSelection field signify italic and
        // oblique, respectively.
        // See: <https://learn.microsoft.com/en-us/typography/opentype/spec/os2#fsselection>
        let fs_selection = os2.fs_selection();
        let style = if fs_selection.contains(SelectionFlags::ITALIC) {
            FontStyle::Italic
        } else if fs_selection.contains(SelectionFlags::OBLIQUE) {
            // A positive `italicAngle` slants counter-clockwise, whereas positive CSS obliques
            // slant clockwise. Hence, we need to negate the angle.
            let angle = post.map(|post| -post.italic_angle().to_f64() as f32);
            FontStyle::Oblique(angle)
        } else {
            FontStyle::Normal
        };
        // The usFontWeightClass field is specified with a 1-1000 range, but
        // we don't clamp here because variable fonts could potentially
        // have a value outside of that range.
        // See <https://learn.microsoft.com/en-us/typography/opentype/spec/os2#usweightclass>
        let weight = FontWeight::new(os2.us_weight_class() as f32);
        (width, style, weight)
    }

    fn from_head(head: Head<'_>) -> (FontWidth, FontStyle, FontWeight) {
        let mac_style = head.mac_style();
        let style = if mac_style.contains(MacStyle::ITALIC) {
            FontStyle::Italic
        } else {
            FontStyle::default()
        };
        let weight = if mac_style.contains(MacStyle::BOLD) {
            FontWeight::BOLD
        } else {
            FontWeight::default()
        };
        (FontWidth::default(), style, weight)
    }

    if let Ok(os2) = font.os2() {
        // Prefer values from the OS/2 table if it exists. We also use
        // the post table to extract the angle for oblique styles.
        from_os2_post(os2, font.post().ok())
    } else if let Ok(head) = font.head() {
        // Otherwise, fall back to the macStyle field of the head table.
        from_head(head)
    } else {
        (
            FontWidth::default(),
            FontStyle::Normal,
            FontWeight::default(),
        )
    }
}

/// Helper for specifying aspects of a font's metadata to be overridden when the
/// font is registered. Helpful when implementing a `@font-face`-like API, which
/// allows those defining the fonts to specify certain font properties manually.
#[derive(Copy, Clone, Debug, Default)]
pub struct FontInfoOverride<'a> {
    /// Font family name to be used instead of the one specified in the font
    /// itself.
    pub family_name: Option<&'a str>,
    /// Font width to be used instead of the one specified in the font itself.
    pub width: Option<FontWidth>,
    /// Font's visual style / "slope" to be used instead of the one specified in
    /// the font itself.
    pub style: Option<FontStyle>,
    /// Font weight to be used instead of the one specified in the font itself.
    pub weight: Option<FontWeight>,
    /// Default values for the font's variation axes. Axes not included within
    /// the font will be ignored.
    pub axes: Option<&'a [(Tag, f32)]>,
    /// The codepoints the font may be used for. The font is ignored for all other codepoints.
    ///
    /// This can be used to implement CSS's [`unicode-range`].
    ///
    /// [`unicode-range`]: https://www.w3.org/TR/css-fonts-4/#unicode-range-desc
    pub unicode_range: Option<&'a UnicodeRangeSet>,
}

#[cfg(test)]
mod tests {
    use alloc::sync::Arc;

    use super::*;
    use crate::SourceId;

    const ROBOTO: &[u8] =
        include_bytes!("../../parley_dev/assets/fonts/roboto_fonts/Roboto-Regular.ttf");
    const ROBOTO_FLEX: &[u8] =
        include_bytes!("../../parley_dev/assets/fonts/roboto_fonts/RobotoFlex-VariableFont.ttf");

    fn font_info(data: &[u8]) -> FontInfo {
        try_font_info(data).unwrap()
    }

    fn try_font_info(data: &[u8]) -> Option<FontInfo> {
        let source = SourceInfo::new(
            SourceId::new(),
            SourceKind::Memory(Blob::new(Arc::new(data.to_vec()))),
        );
        FontInfo::from_source(source, 0)
    }

    /// Where the record of the table `tag` is in a font's table directory: the
    /// 16-byte records of a tag, a checksum, an offset and a length, after the
    /// 12-byte header.
    fn table_record(data: &[u8], tag: [u8; 4]) -> usize {
        let num_tables = usize::from(u16::from_be_bytes([data[4], data[5]]));
        (0..num_tables)
            .map(|i| 12 + i * 16)
            .find(|&record| data[record..record + 4] == tag)
            .unwrap()
    }

    /// Roboto with its `head` table's `unitsPerEm` set to `units_per_em`.
    fn roboto_with_units_per_em(units_per_em: u16) -> alloc::vec::Vec<u8> {
        let mut data = ROBOTO.to_vec();
        let record = table_record(&data, *b"head");
        let offset = u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap());
        // `unitsPerEm` is 18 bytes into `head`.
        let at = usize::try_from(offset).unwrap() + 18;
        data[at..at + 2].copy_from_slice(&units_per_em.to_be_bytes());
        data
    }

    #[test]
    fn variable_weight_synthesis_uses_axis_default() {
        let mut font = font_info(ROBOTO_FLEX);
        let axes = [(Tag::new(b"wght"), FontWeight::THIN.value())];
        font.apply_override(&FontInfoOverride {
            axes: Some(&axes),
            ..Default::default()
        });

        // Model a face whose declared weight is 400 but whose `wght` axis
        // defaults to 100.
        assert_eq!(font.weight(), FontWeight::NORMAL);
        assert_eq!(
            font.axes()
                .iter()
                .find(|axis| axis.tag == Tag::new(b"wght"))
                .unwrap()
                .default,
            FontWeight::THIN.value()
        );

        let synthesis = font.synthesis(font.width(), font.style(), FontWeight::NORMAL);
        assert_eq!(
            synthesis
                .variation_settings()
                .collect::<alloc::vec::Vec<_>>(),
            [(parlance::Tag::new(b"wght"), FontWeight::NORMAL.value())]
        );
        assert!(!synthesis.embolden());

        let synthesis = font.synthesis(font.width(), font.style(), FontWeight::THIN);
        assert!(!synthesis.any());
    }

    #[test]
    fn static_weight_synthesis_requires_more_than_200_weight_increase() {
        let font = font_info(ROBOTO);

        let synthesis = font.synthesis(
            font.width(),
            font.style(),
            FontWeight::new(font.weight().value() + 1.0),
        );
        assert!(!synthesis.any());

        let synthesis = font.synthesis(
            font.width(),
            font.style(),
            FontWeight::new(font.weight().value() + 201.0),
        );
        assert!(synthesis.embolden());
        assert!(!synthesis.has_variations());
    }

    #[test]
    fn font_without_an_em_is_left_out() {
        assert!(try_font_info(ROBOTO).is_some());
        // Patching the font isn't what leaves it out.
        assert!(try_font_info(&roboto_with_units_per_em(1000)).is_some());
        assert!(try_font_info(&roboto_with_units_per_em(0)).is_none());
    }

    #[test]
    fn font_without_a_head_table_is_left_out() {
        let mut data = ROBOTO.to_vec();
        let record = table_record(&data, *b"head");
        // Another tag in its place, which keeps the records sorted.
        data[record..record + 4].copy_from_slice(b"hea_");
        assert!(try_font_info(&data).is_none());
    }
}
