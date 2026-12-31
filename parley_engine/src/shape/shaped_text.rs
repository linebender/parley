// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Data structures to store the result of shaping.

use core::range::Range;

use alloc::vec::Vec;
use parlance::{BidiLevel, Language, NormalizedCoord, Script};

use crate::{
    CharInfo, FontInstance, Glyph,
    itemize::{Segment, TextRange},
};

use super::{
    Character, CharacterFlags, ShapedCluster, ShapedClusterFlags, Whitespace, atom::ShapedSlice,
    shaper::ShapeOptions,
};

/// Metrics that apply to the glyphs of a font.
///
/// These metrics are scaled by the font size.
///
/// The `underline_*` and `strikethrough_*` fields are derived if not set by the font.
///
// TODO: Perhaps it'd be nicer if we exposed unscaled metrics (design units) instead. This currently
// just follows what `parley` used to do in its `RunMetrics`. If we go unscaled, we should then
// either also store units per em, or em-normalize the values like CSS does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// Distance from the baseline to the top of the alignment box.
    pub ascent: f32,
    /// Distance from the baseline to the bottom of the alignment box.
    pub descent: f32,
    /// Recommended additional spacing between lines.
    pub leading: f32,
    /// Offset of the top of underline decoration from the baseline.
    pub underline_offset: f32,
    /// Thickness of the underline decoration.
    pub underline_size: f32,
    /// Offset of the top of strikethrough decoration from the baseline.
    pub strikethrough_offset: f32,
    /// Thickness of the strikethrough decoration.
    pub strikethrough_size: f32,
    /// Distance from the baseline to the top of a typical English capital.
    pub cap_height: Option<f32>,
    /// Distance from the baseline to the top of the lowercase "x" or
    /// similar character.
    pub x_height: Option<f32>,
}

impl FontMetrics {
    /// Metrics to use when no font is available at all.
    ///
    /// These roughly match common Latin fonts, so that a layout without fonts still has plausible
    /// line heights.
    pub const fn fallback(font_size: f32) -> Self {
        Self {
            ascent: font_size * 0.8,
            descent: font_size * 0.2,
            leading: 0.,
            underline_offset: 0.,
            underline_size: 0.,
            strikethrough_offset: 0.,
            strikethrough_size: 0.,
            cap_height: None,
            x_height: None,
        }
    }

    pub(crate) fn from_harfrust_font(font_instance: &harfrust::Font, font_size: f32) -> Self {
        let metrics = font_instance.metrics().scaled_f32(font_size);
        let style_metrics = font_instance.style_metrics().scaled_f32(font_size);

        // Default values from HarfBuzz: https://github.com/harfbuzz/harfbuzz/blob/12ee77ee00514c442bcd28f9aa9d56b708c37382/src/hb-ot-metrics.cc#L355-L372
        let fallback_decoration_size = font_size / 18.0;

        let line = metrics.h_line().unwrap_or_default();
        let ascent = line.ascender;
        let (underline_offset, underline_size) = if let Some(underline) = style_metrics.underline()
        {
            (underline.position, underline.thickness)
        } else {
            (-fallback_decoration_size, fallback_decoration_size)
        };
        let (strikethrough_offset, strikethrough_size) =
            if let Some(strikethrough) = style_metrics.strike_through() {
                (strikethrough.position, strikethrough.thickness)
            } else {
                (ascent / 2.0, fallback_decoration_size)
            };

        Self {
            ascent,
            descent: -line.descender,
            leading: line.line_gap,
            underline_offset,
            underline_size,
            strikethrough_offset,
            strikethrough_size,
            x_height: metrics.x_height(),
            cap_height: metrics.cap_height(),
        }
    }
}

/// The result of shaping.
///
/// After [analyzing][crate::Analysis] your text, [shape the text][crate::Shaper::shape_text],
/// writing the result into this [`ShapedText`]. This then holds your shaped paragraph of text.
///
/// This shaped text holds spans of the source text's characters that were shaped into
/// [`ShapedCluster`]s. Note that the boundaries of shaped clusters and graphemes need not coincide;
/// see [`ShapedCluster`]s documentation for more information.
///
/// Use [`Self::run_slice`] to get a run's [`ShapedSlice`]. From there, you can interact with slices
/// of shaped text, such as walking [atoms](crate::Atom) (e.g., [`ShapedSlice::atoms_start`]) and
/// [graphemes](crate::Grapheme) (e.g., [`ShapedSlice::graphemes_start`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapedText {
    runs: Vec<ShapedRun>,
    characters: Vec<Character>,
    shaped_clusters: Vec<ShapedCluster>,
    glyphs: Vec<Glyph>,
    fonts: Vec<FontInstance>,
    normalized_coords: Vec<NormalizedCoord>,
    features: Vec<harfrust::Feature>,
    /// See [`Self::has_safe_to_concat_flags`].
    pub(crate) has_safe_to_concat_flags: bool,
}

impl ShapedText {
    /// Create a reusable [`ShapedText`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve capacity for at least `additional_chars` more characters.
    ///
    /// This speculatively reserves capacity for `additional_chars` more clusters and glyphs.
    #[inline]
    pub(crate) fn reserve(&mut self, additional_chars: usize) {
        self.characters.reserve(additional_chars);
        self.shaped_clusters.reserve(additional_chars);
        self.glyphs.reserve(additional_chars);
    }

    /// Clear the result while retaining capacity.
    #[inline]
    pub fn clear(&mut self) {
        self.runs.clear();
        self.characters.clear();
        self.shaped_clusters.clear();
        self.glyphs.clear();
        self.fonts.clear();
        self.normalized_coords.clear();
        self.features.clear();
        self.has_safe_to_concat_flags = false;
    }

    /// Whether this text was shaped with production of [`ShapedCluster::is_safe_to_concat_before`]
    /// flags.
    ///
    /// See the `produce_safe_to_concat_flags` argument of
    /// [`Shaper::shape_text`](crate::Shaper::shape_text).
    #[inline]
    pub fn has_safe_to_concat_flags(&self) -> bool {
        self.has_safe_to_concat_flags
    }

    /// Get a [`ShapedSlice`] of the run at `run_index`.
    pub fn run_slice(&self, run_index: u32) -> ShapedSlice<'_> {
        let run = &self.runs[run_index as usize];
        ShapedSlice {
            characters: &self.characters,

            shaped_clusters: &self.shaped_clusters,
            glyphs: &self.glyphs,

            clusters: run.shaped_clusters_range,
        }
    }

    /// The shaped runs.
    ///
    /// Each run contains glyphs that can be rendered with a single font.
    #[inline(always)]
    pub fn runs(&self) -> &[ShapedRun] {
        &self.runs
    }

    /// Set the advance of the inline object whose shaped cluster is at `cluster_index`, which
    /// indexes into [`Self::shaped_clusters`].
    ///
    /// An inline object's shaped cluster consists of just its U+FFFC character, so it can be found
    /// by searching on [`ShapedCluster::chars_range`].
    ///
    /// Its advance is initially zero, see [`ShapedCluster::is_inline_object`].
    ///
    /// # Panics
    ///
    /// Panics if the shaped cluster is not an inline object.
    pub fn set_inline_object_advance(&mut self, cluster_index: u32, advance: f32) {
        let cluster = &mut self.shaped_clusters[cluster_index as usize];
        assert!(
            cluster.is_inline_object(),
            "shaped cluster {cluster_index} is not an inline object"
        );
        cluster.advance = advance;
    }

    /// Escape hatch for `parley` tests that remap style indices to check whether layouts are
    /// otherwise identical. This is not for public consumption!
    #[doc(hidden)]
    #[inline(always)]
    pub fn remap_styles(&mut self, remap: &[u16]) {
        for character in self.characters.iter_mut() {
            character.style_index = remap[character.style_index as usize];
        }
        for shaped_cluster in self.shaped_clusters.iter_mut() {
            shaped_cluster.style_index = remap[shaped_cluster.style_index as usize];
        }
    }

    /// The character data of the text, in logical order.
    ///
    /// [`ShapedRun::characters_range`] indexes into this. The nth [`Character`] corresponds exactly
    /// to the nth character of the source text (in the Unicode scalar value sense). This contains
    /// every character of the source text unless shaping was aborted due to
    /// [`FontSelector::select_font`][crate::FontSelector::select_font] failing to return a font.
    #[inline(always)]
    pub fn characters(&self) -> &[Character] {
        &self.characters
    }

    /// The shaped clusters.
    ///
    /// [`ShapedRun::shaped_clusters_range`] indexes into this.
    #[inline(always)]
    pub fn shaped_clusters(&self) -> &[ShapedCluster] {
        &self.shaped_clusters
    }

    /// The shaped glyphs.
    ///
    /// [`ShapedRun::glyphs_range`] indexes into this.
    #[inline(always)]
    pub fn glyphs(&self) -> &[Glyph] {
        &self.glyphs
    }

    /// The fonts.
    ///
    /// [`ShapedRun::font_index`] indexes into this.
    #[inline(always)]
    pub fn fonts(&self) -> &[FontInstance] {
        &self.fonts
    }

    /// The normalized font coordinates used by runs in this shaped text.
    ///
    /// [`ShapedRun::normalized_coords_range`] splits this into per-run slices.
    #[inline(always)]
    pub fn normalized_coords(&self) -> &[NormalizedCoord] {
        &self.normalized_coords
    }

    /// The font features used by runs in this shaped text.
    ///
    /// [`ShapedRun::features_range`] splits this into per-run slices.
    #[inline(always)]
    pub(crate) fn features(&self) -> &[harfrust::Feature] {
        &self.features
    }

    pub(crate) fn push_run(
        &mut self,
        text: &str,
        range: TextRange,
        segment: &Segment,
        options: &ShapeOptions<'_>,
        char_info: &[CharInfo],
        char_style_indices: &[u16],
        font: &FontInstance,
        glyph_buffer: &harfrust::Buffer,
        font_instance: &harfrust::Font,
        features: &[harfrust::Feature],
    ) {
        debug_assert_eq!(
            range.char_range.end - range.char_range.start,
            text[range.byte_range].chars().count(),
            "The claimed character range and the text's covered byte range should agree"
        );

        let normalized_coords_range = {
            let start = self.normalized_coords.len();
            self.normalized_coords.extend(
                font_instance
                    .normalized_coords()
                    .iter()
                    .map(|c| NormalizedCoord::from_bits(c.to_bits())),
            );
            Range::from(start..self.normalized_coords.len())
        };

        let features_range = {
            let start = self.features.len();
            self.features.extend_from_slice(features);
            Range::from(start..self.features.len())
        };

        let font_index = self
            .fonts
            .iter()
            .position(|f| f == font)
            .unwrap_or_else(|| {
                let index = self.fonts.len();
                self.fonts.push(font.clone());
                index
            });

        let scale_factor = options.font_size / f32::from(font_instance.units_per_em());
        let font_metrics = FontMetrics::from_harfrust_font(font_instance, options.font_size);

        // Push all characters.
        let characters_start = self.characters.len();
        for (((byte_offset, ch), info), style_index) in text[range.byte_range]
            .char_indices()
            .zip(&char_info[range.char_range])
            .zip(&char_style_indices[range.char_range])
        {
            self.characters.push(Character {
                text_byte_start: (range.byte_range.start + byte_offset) as u32,
                style_index: *style_index,
                whitespace: Whitespace::from_char(ch),
                text_spacing_trim_class: info.text_spacing_trim_class,
                flags: CharacterFlags::new(
                    ch,
                    info.is_word_boundary(),
                    info.is_soft_wrap_opportunity(),
                    info.is_default_ignorable(),
                )
                .with_inline_object(info.is_inline_object())
                .with_bidi_reset_at_line_end(info.is_bidi_reset_at_line_end()),
                grapheme_start: info.is_grapheme_start(),
            });
        }
        let (shaped_clusters_range, glyphs_range) = push_glyph_buffer(
            &mut self.shaped_clusters,
            &mut self.glyphs,
            glyph_buffer,
            scale_factor,
            segment.bidi_level.is_rtl(),
            &self.characters,
            Range::from(characters_start..self.characters.len()),
            self.has_safe_to_concat_flags,
        );

        self.runs.push(ShapedRun {
            range,
            font_size: options.font_size,
            point_size: options.point_size,
            font_index,
            characters_range: Range::from(characters_start as u32..self.characters.len() as u32),
            shaped_clusters_range,
            glyphs_range,
            normalized_coords_range,
            features_range,
            bidi_level: segment.bidi_level,
            script: segment.script,
            language: options.language,
            font_metrics,
        });
    }
}

/// One shaped run, belonging to a [`ShapedText`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ShapedRun {
    /// The range of text this run corresponds to.
    pub range: TextRange,
    /// Font size.
    pub font_size: f32,
    /// The run's [`ShapeOptions::point_size`].
    pub point_size: f32,
    /// This run's font, as an index into [`ShapedText::fonts`].
    pub font_index: usize,
    /// This run's characters, as a range into [`ShapedText::characters`].
    pub characters_range: Range<u32>,
    /// This run's shaped clusters, as a range into [`ShapedText::shaped_clusters`].
    pub shaped_clusters_range: Range<u32>,
    /// This run's glyphs, as a range into [`ShapedText::glyphs`].
    pub glyphs_range: Range<usize>,
    /// The normalized variation coords of this run, as a range into [`ShapedText::normalized_coords`].
    pub normalized_coords_range: Range<usize>,
    /// The bidi level of the run.
    pub bidi_level: BidiLevel,
    /// The script this run was shaped with.
    pub script: Script,
    /// The language this run was shaped with.
    pub language: Option<Language>,
    /// The font metrics of this run.
    pub font_metrics: FontMetrics,
    /// The font features this run was shaped with, as a range into [`ShapedText::features`].
    pub(crate) features_range: Range<usize>,
}

/// Append the clusters and glyphs of `glyph_buffer`.
pub(crate) fn push_glyph_buffer(
    shaped_clusters: &mut Vec<ShapedCluster>,
    glyphs: &mut Vec<Glyph>,
    glyph_buffer: &harfrust::Buffer,
    font_unit_scale: f32,
    is_rtl: bool,
    characters: &[Character],
    characters_range: Range<usize>,
    produce_safe_to_concat_flags: bool,
) -> (Range<u32>, Range<usize>) {
    // `HarfRust` returns glyphs in visual order, so we need to process them as such while
    // maintaining logical ordering of clusters.
    let glyph_infos = glyph_buffer.glyph_infos();
    let glyph_positions = glyph_buffer.glyph_positions();
    let shaped_clusters_start = shaped_clusters.len();
    let glyphs_start = glyphs.len();

    if !is_rtl {
        process_shaped_clusters(
            shaped_clusters,
            glyphs,
            font_unit_scale,
            glyph_infos.iter(),
            glyph_positions.iter(),
            characters,
            characters_range,
            produce_safe_to_concat_flags,
        );
    } else {
        process_shaped_clusters(
            shaped_clusters,
            glyphs,
            font_unit_scale,
            glyph_infos.iter().rev(),
            glyph_positions.iter().rev(),
            characters,
            characters_range,
            produce_safe_to_concat_flags,
        );
        // Reverse each cluster's glyphs, such that they are in paint order.
        //
        // TODO: could this become a single `reverse` over the range?
        for cluster in &shaped_clusters[shaped_clusters_start..] {
            if cluster.glyph_len() > 1 {
                let start = cluster.glyph_offset as usize;
                glyphs[start..start + cluster.glyph_len() as usize].reverse();
            }
        }
    }

    (
        Range::from(shaped_clusters_start as u32..shaped_clusters.len() as u32),
        Range::from(glyphs_start..glyphs.len()),
    )
}

/// Processes shaped glyphs from `HarfRust` and converts them into `ShapedCluster` and `Glyph`.
///
/// # Parameters
///
/// ## Output Parameters (mutated by this function):
/// * `shaped_clusters` - Vector where new `ShapedCluster` entries will be pushed.
/// * `glyphs` - Vector where new `Glyph` entries will be pushed. Note: single-glyph clusters
///   with zero offsets are inlined directly into `ShapedCluster`.
///
/// ## Input Parameters:
/// * `scale_factor` - Scaling factor used to convert font units to the target size.
/// * `glyph_infos` - `HarfRust` glyph information in logical order (i.e., reversed for RTL runs).
/// * `glyph_positions` - `HarfRust` glyph positioning data in logical order (i.e., reversed for RTL
///   runs).
/// * `characters` - The characters that the shaped clusters' character ranges index into.
/// * `characters_range` - The range of `characters` that was shaped. A glyph's `HarfRust` cluster
///   value is the offset of its cluster's first character from the start of this range. The last
///   cluster extends to the end of this range.
/// * `produce_safe_to_concat_flags` - Whether `HarfRust` was asked to produce the unsafe-to-concat
///   glyph flags.
fn process_shaped_clusters<'a>(
    shaped_clusters: &mut Vec<ShapedCluster>,
    glyphs: &mut Vec<Glyph>,
    scale_factor: f32,
    glyph_infos: impl Iterator<Item = &'a harfrust::GlyphInfo>,
    glyph_positions: impl Iterator<Item = &'a harfrust::GlyphPosition>,
    characters: &[Character],
    characters_range: Range<usize>,
    produce_safe_to_concat_flags: bool,
) {
    struct Cluster {
        id: u32,
        characters_start: usize,
        glyphs_start: usize,
        glyphs: u32,
        inline_glyph: Option<Glyph>,
        advance: f32,
        safe_to_break_before: bool,
        safe_to_concat_before: bool,
    }

    /// Flush `cluster`, whose characters end at `char_end`, onto `shaped_clusters`.
    #[inline(always)]
    fn flush(
        cluster: &Cluster,
        char_end: usize,
        characters: &[Character],
        shaped_clusters: &mut Vec<ShapedCluster>,
        glyphs: &mut Vec<Glyph>,
    ) {
        let first_character = &characters[cluster.characters_start];
        let is_newline = first_character.whitespace == Whitespace::Newline;
        let is_inline_object = first_character.flags.is_inline_object();
        debug_assert!(
            !is_inline_object || char_end - cluster.characters_start == 1,
            "an inline object must be a cluster of its own"
        );
        let (glyph_offset, glyph_len, inline_glyph, advance) = if is_newline || is_inline_object {
            // Elide glyphs and advances of newlines and inline objects. Note that inline objects'
            // advances can be set later by the user.
            (cluster.glyphs_start as u32, 0, false, 0.)
        } else if let Some(inline_glyph) = cluster.inline_glyph {
            (inline_glyph.id, 1, true, cluster.advance)
        } else {
            let mut advance = cluster.advance;
            let glyph_len = u8::try_from(cluster.glyphs).unwrap_or_else(|_| {
                // If more than 255 glyphs were produced, we keep only the first 255, drop the rest,
                // and recompute the advance. This should only happen with artificial input, like
                // 255+ invisible characters inside a ligature, or a hostile font.
                glyphs.truncate(cluster.glyphs_start + usize::from(u8::MAX));
                advance = glyphs[cluster.glyphs_start..]
                    .iter()
                    .map(|g| g.advance)
                    .sum();
                u8::MAX
            });
            (cluster.glyphs_start as u32, glyph_len, false, advance)
        };

        shaped_clusters.push(ShapedCluster {
            chars_range: Range::from(cluster.characters_start as u32..char_end as u32),
            style_index: first_character.style_index,
            flags: ShapedClusterFlags::new(glyph_len)
                .with_grapheme_start(first_character.grapheme_start)
                .with_safe_to_break_before(cluster.safe_to_break_before)
                .with_safe_to_concat_before(cluster.safe_to_concat_before)
                .with_inline_glyph(inline_glyph)
                .with_inline_object(is_inline_object)
                .with_internal_soft_wrap_opportunity(
                    characters[cluster.characters_start + 1..char_end]
                        .iter()
                        .any(|character| character.flags.is_soft_wrap_opportunity()),
                )
                .with_first_char(
                    first_character.flags.is_soft_wrap_opportunity(),
                    first_character.whitespace,
                    first_character.flags.is_default_ignorable(),
                ),
            glyph_offset,
            advance,
        });
    }

    let mut cluster = Cluster {
        id: 0,
        characters_start: characters_range.start,
        glyphs_start: glyphs.len(),
        glyphs: 0,
        inline_glyph: None,
        advance: 0.,
        safe_to_break_before: true,
        // A run without glyphs is not necessarily safe to concat: `HarfRust` only produces flags on
        // glyphs, and a run can be glyphless conditional on the text before it.
        safe_to_concat_before: false,
    };

    for (glyph_info, glyph_pos) in glyph_infos.zip(glyph_positions) {
        if glyph_info.cluster != cluster.id {
            let char_end = characters_range.start + glyph_info.cluster as usize;
            flush(&cluster, char_end, characters, shaped_clusters, glyphs);

            cluster = Cluster {
                id: glyph_info.cluster,
                characters_start: char_end,
                glyphs_start: glyphs.len(),
                glyphs: 0,
                inline_glyph: None,
                advance: 0.,
                safe_to_break_before: true,
                safe_to_concat_before: false,
            };
        }

        if cluster.glyphs == 0 {
            cluster.safe_to_break_before = !glyph_info.unsafe_to_break();

            // Without the flag being produced, we can't know whether it's safe to concat.
            cluster.safe_to_concat_before =
                produce_safe_to_concat_flags && !glyph_info.unsafe_to_concat();
        }

        let glyph = Glyph {
            id: glyph_info.glyph_id,
            x: (glyph_pos.x_offset as f32) * scale_factor,
            // Convert from font space (Y-up) to layout space (Y-down)
            y: -(glyph_pos.y_offset as f32) * scale_factor,
            advance: (glyph_pos.x_advance as f32) * scale_factor,
        };
        if cluster.glyphs == 0 && glyph.x == 0. && glyph.y == 0. {
            // Defer this potential zero-offset, single glyph cluster
            cluster.inline_glyph = Some(glyph);
        } else {
            if let Some(pending_glyph) = cluster.inline_glyph.take() {
                glyphs.push(pending_glyph);
            }
            glyphs.push(glyph);
        }
        cluster.advance += glyph.advance;
        cluster.glyphs += 1;
    }

    // Flush the final cluster.
    flush(
        &cluster,
        characters_range.end,
        characters,
        shaped_clusters,
        glyphs,
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use alloc::{string::String, sync::Arc, vec, vec::Vec};

    use icu_properties::{CodePointSetData, props::DefaultIgnorableCodePoint};
    use linebender_resource_handle::{Blob, FontData};
    use parlance::Synthesis;
    use parley_data::Properties;

    use crate::{
        Analysis, AnalysisOptions, Analyzer, FontInstance, FontInstanceRef, FontSelector,
        RangedFeature, ShapeOptions, Shaper,
        analysis::requires_font_coverage,
        itemize::{Segment, TextRange},
        shape::CharCluster,
    };

    use super::ShapedText;

    pub(crate) const ROBOTO: &[u8] =
        include_bytes!("../../../parley_dev/assets/fonts/roboto_fonts/Roboto-Regular.ttf");
    pub(crate) const NOTO_KUFI_ARABIC: &[u8] =
        include_bytes!("../../../parley_dev/assets/fonts/noto_fonts/NotoKufiArabic-Regular.otf");
    const NOTO_COLOR_EMOJI: &[u8] = include_bytes!(
        "../../../parley_dev/assets/fonts/noto_color_emoji/NotoColorEmoji-Subset.ttf"
    );

    pub(crate) trait SelectFont {
        fn select_font(&mut self, cluster: &mut CharCluster) -> FontInstanceRef<'_>;
    }

    /// Shapes everything with a single font.
    pub(crate) struct SingleFont(pub(crate) FontInstance);

    impl SelectFont for SingleFont {
        fn select_font(&mut self, _cluster: &mut CharCluster) -> FontInstanceRef<'_> {
            self.0.as_ref()
        }
    }

    /// Shapes clusters starting with a particular character with one font, and all other clusters
    /// with another, to split the text into runs at that character.
    pub(crate) struct FontForChar {
        pub(crate) ch: char,
        pub(crate) font: FontInstance,
        pub(crate) other_font: FontInstance,
    }

    impl SelectFont for FontForChar {
        fn select_font(&mut self, cluster: &mut CharCluster) -> FontInstanceRef<'_> {
            if cluster.chars()[0].ch == self.ch {
                self.font.as_ref()
            } else {
                self.other_font.as_ref()
            }
        }
    }

    struct TestSelector<'a, F> {
        fonts: F,
        run_features: core::slice::Iter<'a, &'a [RangedFeature]>,
    }

    impl<F: SelectFont> FontSelector for TestSelector<'_, F> {
        fn select_font(
            &mut self,
            _segment: &Segment,
            cluster: &mut CharCluster,
        ) -> Option<FontInstanceRef<'_>> {
            Some(self.fonts.select_font(cluster))
        }

        fn shape_options(
            &mut self,
            _segment: &Segment,
            _run: TextRange,
            _font: FontInstanceRef<'_>,
        ) -> ShapeOptions<'_> {
            ShapeOptions {
                font_size: 32.0,
                point_size: 32.0,
                language: None,
                features: self.run_features.next().copied().unwrap_or_default(),
                variations: &[],
            }
        }
    }

    fn analyze(text: &str, grapheme_segmentation_resets: &[usize]) -> Analysis {
        let mut analysis = Analysis::new();
        Analyzer::new().analyze(
            text,
            &AnalysisOptions {
                line_break: &[],
                line_break_override: None,
                grapheme_segmentation_resets,
                ..AnalysisOptions::default()
            },
            &mut analysis,
            &crate::AnalysisDataSources::default(),
        );
        analysis
    }

    pub(crate) fn font_instance(font_data: &'static [u8]) -> FontInstance {
        FontInstance {
            font: FontData::new(Blob::new(Arc::new(font_data)), 0),
            synthesis: Synthesis::default(),
        }
    }

    fn shape_with_font(text: &str, font_data: &'static [u8]) -> ShapedText {
        shape_with_font_selector(text, SingleFont(font_instance(font_data)), false)
    }

    pub(crate) fn shape_runs_with_features(
        text: &str,
        fonts: impl SelectFont,
        shaping_boundaries: &[usize],
        run_features: &[&[RangedFeature]],
        produce_safe_to_concat_flags: bool,
    ) -> ShapedText {
        let analysis = analyze(text, &[]);
        let mut shaper = Shaper::default();
        let mut shaped = ShapedText::new();

        let char_count = text.chars().count();
        let char_style_indices = vec![0; char_count];
        shaper.shape_text(
            text,
            &analysis,
            &char_style_indices,
            shaping_boundaries,
            TestSelector {
                fonts,
                run_features: run_features.iter(),
            },
            produce_safe_to_concat_flags,
            &mut shaped,
        );
        shaped
    }

    pub(crate) fn shape_with_font_selector(
        text: &str,
        fonts: impl SelectFont,
        produce_safe_to_concat_flags: bool,
    ) -> ShapedText {
        shape_runs_with_features(text, fonts, &[], &[], produce_safe_to_concat_flags)
    }

    /// A run can shape into no glyphs at all: `HarfRust` normally shapes `default-ignorable`
    /// characters (like a soft-hyphen) into a space glyph with zero advance, but if the space glyph
    /// is not available, it just deletes the character.
    ///
    /// This checks whether we handle that.
    #[test]
    fn run_without_glyphs_is_kept() {
        // The soft hyphen is `default-ignorable`, and is a grapheme of its own, so font selection
        // gives it a run of its own.
        let shaped = shape_with_font_selector(
            "a\u{00AD}b",
            FontForChar {
                ch: '\u{00AD}',
                // Our Noto Color Emoji subset has no space character.
                font: font_instance(NOTO_COLOR_EMOJI),
                other_font: font_instance(ROBOTO),
            },
            false,
        );

        assert_eq!(
            shaped.characters().iter().count(),
            3,
            "the characters of a run without glyphs are shaped"
        );
        let [a, soft_hyphen, b] = shaped.runs() else {
            panic!("expected three runs, got {}", shaped.runs().len());
        };
        assert_eq!(a.characters_range, (0..1).into());
        assert_eq!(soft_hyphen.characters_range, (1..2).into());
        assert_eq!(b.characters_range, (2..3).into());

        assert!(soft_hyphen.glyphs_range.is_empty());

        // The soft-hyphen's run should have a single cluster, and it must be without glyphs.
        let clusters = shaped.run_slice(1).shaped_clusters();
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].glyph_len(), 0);
        assert_eq!(clusters[0].advance, 0.);
        assert_eq!(clusters[0].chars_range(), 1..2);
    }

    /// A font lacking a default ignorable character draws it as `.notdef` exactly when we've
    /// classified the character as requiring font coverage. Otherwise it's hidden by `HarfRust`.
    #[test]
    fn default_ignorables_are_hidden_unless_requiring_font_coverage() {
        let text: String = CodePointSetData::new::<DefaultIgnorableCodePoint>()
            .iter_ranges()
            .flatten()
            .filter_map(char::from_u32)
            // Zero-width space after each character puts every character in its own grapheme.
            .flat_map(|ch| [ch, '\u{200B}'])
            .collect();
        let chars: Vec<char> = text.chars().collect();

        let shaped = shape_with_font(&text, ROBOTO);
        for run_index in 0..shaped.runs().len() as u32 {
            let run = shaped.run_slice(run_index);
            for cluster_index in run.shaped_clusters_range() {
                let chars_range = shaped.shaped_clusters()[cluster_index as usize].chars_range();
                let chars = &chars[chars_range.start as usize..chars_range.end as usize];
                let mut glyphs = run.shaped_cluster_glyphs(cluster_index);
                let is_notdef = glyphs.any(|glyph| glyph.id == 0);
                let requires_coverage = chars
                    .iter()
                    .any(|&ch| requires_font_coverage(ch, Properties::get(ch)));
                assert_eq!(is_notdef, requires_coverage, "{chars:?}");
            }
        }
    }

    /// [U+0600 U+0623 U+064F] is a single grapheme, but U+0600 has bidi class AN while the
    /// following characters resolve to a different bidi level, so the grapheme is split over the
    /// segments [U+0600] [U+0623 U+064F]. Segment boundaries don't force a grapheme boundary:
    /// the grapheme spans across two shaped runs.
    #[test]
    fn one_grapheme_split_across_segments() {
        let shaped = shape_with_font("\u{0600}\u{0623}\u{064F}", NOTO_KUFI_ARABIC);

        let grapheme_starts: Vec<bool> =
            shaped.characters.iter().map(|c| c.grapheme_start).collect();
        assert_eq!(grapheme_starts, [true, false, false]);

        let clusters: Vec<(u32, u32, bool)> = shaped
            .shaped_clusters
            .iter()
            .map(|c| {
                (
                    c.chars_range().start,
                    c.chars_range().end,
                    c.is_grapheme_start(),
                )
            })
            .collect();
        assert_eq!(clusters, [(0, 1, true), (1, 3, false)]);

        assert_eq!(shaped.runs().len(), 2);
        let (first, second) = (shaped.run_slice(0), shaped.run_slice(1));
        assert!(!first.grapheme_continues_before());
        assert!(first.grapheme_continues_after());
        assert!(second.grapheme_continues_before());
        assert!(!second.grapheme_continues_after());

        // The runs' atoms and graphemes stop at the run edges, and report the continuation.
        let atom = first.atoms_start().next().unwrap();
        assert_eq!(atom.char_range(), 0..1);
        assert!(!atom.grapheme_continues_before());
        assert!(atom.grapheme_continues_after());
        let atom = second.atoms_end().prev().unwrap();
        assert_eq!(atom.char_range(), 1..3);
        assert!(atom.grapheme_continues_before());
        assert!(!atom.grapheme_continues_after());

        let grapheme = first.graphemes_start().next().unwrap();
        assert_eq!(grapheme.char_range(), 0..1);
        assert!(!grapheme.continues_before());
        assert!(grapheme.continues_after());
        let grapheme = second.graphemes_end().prev().unwrap();
        assert_eq!(grapheme.char_range(), 1..3);
        assert!(grapheme.continues_before());
        assert!(!grapheme.continues_after());
        // And walking the other way.
        let grapheme = first.graphemes_end().prev().unwrap();
        assert!(!grapheme.continues_before() && grapheme.continues_after());
        let grapheme = second.graphemes_start().next().unwrap();
        assert!(grapheme.continues_before() && !grapheme.continues_after());
    }

    /// "ffi" is three graphemes but shapes into one cluster.
    #[test]
    fn three_graphemes_one_cluster() {
        let shaped = shape_with_font("ffi", ROBOTO);

        let grapheme_starts: Vec<bool> =
            shaped.characters.iter().map(|c| c.grapheme_start).collect();
        assert_eq!(grapheme_starts, [true, true, true]);

        let clusters: Vec<(u32, u32, bool)> = shaped
            .shaped_clusters
            .iter()
            .map(|c| {
                (
                    c.chars_range().start,
                    c.chars_range().end,
                    c.is_grapheme_start(),
                )
            })
            .collect();
        assert_eq!(clusters, [(0, 3, true)]);
    }

    #[test]
    fn newlines_removed() {
        for newline in ["\n", "\r", "\u{2028}", "\u{2029}"] {
            let shaped = shape_with_font(&alloc::format!("a{newline}b"), ROBOTO);

            let index = shaped
                .shaped_clusters
                .iter()
                .position(|cluster| cluster.chars_range().start == 1)
                .unwrap();
            let newline_cluster = &shaped.shaped_clusters[index];
            assert_eq!(newline_cluster.glyph_len(), 0, "newline glyphs are removed");
            assert_eq!(newline_cluster.advance, 0., "newline advance is set to 0");
        }
    }

    #[test]
    fn shaping_boundary_and_grapheme_segmentation_reset() {
        // Normally, when there are three regional indicator symbols, the first two form a flag
        // grapheme.
        //
        // But here we shape with a shaping boundary after the first symbol. If we used a font with
        // flag emojis, that would let the last two symbols shape into a flag emoji. The grapheme of
        // the first two symbols still spans that boundary, unless we also reset grapheme
        // segmentation there. In that case, it's the last two symbols that form a grapheme.
        let text = "\u{1F1E6}\u{1F1E7}\u{1F1E8}";

        let shape = |grapheme_segmentation_resets: &[usize]| {
            let analysis = analyze(text, grapheme_segmentation_resets);
            let mut shaped = ShapedText::new();
            Shaper::default().shape_text(
                text,
                &analysis,
                &[0; 3],
                &[4],
                TestSelector {
                    fonts: SingleFont(font_instance(ROBOTO)),
                    run_features: [].iter(),
                },
                false,
                &mut shaped,
            );
            shaped
        };
        let grapheme_starts = |shaped: &ShapedText| -> Vec<bool> {
            shaped.characters.iter().map(|c| c.grapheme_start).collect()
        };

        let shaped = shape(&[]);
        assert_eq!(shaped.runs().len(), 2);
        assert_eq!(grapheme_starts(&shaped), [true, false, true]);
        assert!(shaped.run_slice(0).grapheme_continues_after());
        assert!(shaped.run_slice(1).grapheme_continues_before());

        let shaped = shape(&[4]);
        assert_eq!(shaped.runs().len(), 2);
        assert_eq!(grapheme_starts(&shaped), [true, true, false]);
        assert!(!shaped.run_slice(0).grapheme_continues_after());
        assert!(!shaped.run_slice(1).grapheme_continues_before());
    }
}
