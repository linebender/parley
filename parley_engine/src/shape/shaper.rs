// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Shaping of text.

use alloc::vec::Vec;
use core::range::Range;
use harfrust::ShapeOptions as HarfShapeOptions;
use linebender_resource_handle::{Blob, FontData};
use parlance::{FontFeature, FontVariation, Language};

use crate::{
    Analysis, CharInfo, FontMetrics, ShapedText,
    itemize::{Segment, TextRange},
    lru_cache::{LruCache, LruStore},
    shape::{CharCluster, cache},
};

/// A [`FontFeature`] applied to a range of characters within a run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangedFeature {
    /// The OpenType font feature setting.
    pub feature: FontFeature,
    /// The range of character indices (unicode scalar values) within the font run
    /// to which [`Self::feature`] applies.
    ///
    /// Must be non-empty and within the run (`start < end && end <= len`).
    pub range: Range<u32>,
}

impl RangedFeature {
    fn to_harfrust(self, run_len: u32) -> harfrust::Feature {
        assert!(
            self.range.start < self.range.end && self.range.end <= run_len,
            "feature range {:?} is invalid for run of length {run_len}",
            self.range,
        );
        // TODO: In theory, if any of these features span the entire run, we could convert them into a HarfRust feature
        // with range GLOBAL_START..GLOBAL_END, which might be slightly more optimised.
        harfrust::Feature {
            tag: harfrust::Tag::new(&self.feature.tag.to_bytes()),
            value: u32::from(self.feature.value),
            start: self.range.start,
            end: self.range.end,
        }
    }
}

/// Shaping options for one font run, returned by [`FontSelector::shape_options`].
///
/// Split the text via [`FontSelector::next_shaping_boundary`] wherever these options change independently of
/// segment or font boundaries.
#[derive(Debug)]
pub struct ShapeOptions<'a> {
    /// The font size to shape the run with.
    ///
    /// This is a number of device/physical points, i.e. the logical font size
    /// multiplied by any active scale factor.
    pub font_size: f32,
    /// The logical font size in points (CSS pixels), i.e. ignoring any scale factor.
    ///
    /// Used by size-dependent shaping, such as the AAT `trak` table's tracking.
    pub point_size: f32,
    /// The language to shape the run with.
    pub language: Option<Language>,
    /// The font features to shape the run with.
    ///
    /// If there are overlapping font features with duplicate [tags][`FontFeature::tag`], later
    /// values override earlier values.
    pub features: &'a [RangedFeature],
    /// The font variations to shape the run with.
    pub variations: &'a [FontVariation],
}

/// The font instance to shape a segment with.
#[derive(Clone, Debug, PartialEq)]
pub struct FontInstance {
    /// The font.
    pub font: FontData,
    /// Font synthesis suggestions.
    // TODO: Synthesis carries more than we need: shaping only uses its variation settings. We can
    // likely change this to opaque user data.
    pub synthesis: parlance::Synthesis,
}

impl FontInstance {
    /// Borrow this font instance.
    #[inline]
    pub fn as_ref(&self) -> FontInstanceRef<'_> {
        FontInstanceRef {
            data: &self.font.data,
            index: self.font.index,
            synthesis: &self.synthesis,
        }
    }
}

/// A borrowed [`FontInstance`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontInstanceRef<'a> {
    /// Blob containing the content of the font file.
    pub data: &'a Blob<u8>,
    /// Index of the font in a collection, or 0 for a single font.
    pub index: u32,
    /// Font synthesis suggestions.
    pub synthesis: &'a parlance::Synthesis,
}

impl From<FontInstanceRef<'_>> for FontInstance {
    #[inline]
    fn from(font: FontInstanceRef<'_>) -> Self {
        Self {
            font: FontData {
                data: font.data.clone(),
                index: font.index,
            },
            synthesis: *font.synthesis,
        }
    }
}

/// Reusable scratch to shape text using [`Self::shape_text`].
pub struct Shaper {
    shape_data_cache: LruCache<cache::ShapeDataKey, harfrust::Font>,
    shape_instance_cache: LruCache<cache::ShapeInstanceId, harfrust::Font>,
    shape_plan_cache: LruStore<(cache::ShapeDataKey, harfrust::ShapePlan)>,
    buffer: harfrust::Buffer,
    features: Vec<harfrust::Feature>,
    char_cluster: CharCluster,
}

impl Default for Shaper {
    fn default() -> Self {
        const MAX_ENTRIES: usize = 16;
        Self {
            shape_data_cache: LruCache::new(MAX_ENTRIES),
            shape_instance_cache: LruCache::new(MAX_ENTRIES),
            shape_plan_cache: LruStore::new(MAX_ENTRIES),
            buffer: harfrust::Buffer::new(),
            features: Vec::new(),
            char_cluster: CharCluster::default(),
        }
    }
}

impl core::fmt::Debug for Shaper {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Shaper").finish_non_exhaustive()
    }
}

impl Shaper {
    /// Returns the metrics for `font` at `font_size`.
    ///
    /// # Panics
    ///
    /// Panics if `font` is malformed.
    pub fn font_metrics(
        &mut self,
        font: FontInstanceRef<'_>,
        font_size: f32,
        variations: &[FontVariation],
    ) -> FontMetrics {
        // Make sure to sync with `shape_segment`
        let base_font = self.shape_data_cache.entry(
            cache::ShapeDataKey::new(font.data.id(), font.index),
            || {
                let (data, _) = font.data.clone().into_raw_parts();
                harfrust::Font::new(data, font.index).unwrap()
            },
        );
        let instance = self.shape_instance_cache.entry(
            cache::ShapeInstanceKey::new(
                font.data.id(),
                font.index,
                font.synthesis,
                Some(variations),
            ),
            || {
                base_font
                    .instance_builder()
                    .variations(variations_iter(font.synthesis, variations))
                    .build()
            },
        );
        FontMetrics::from_harfrust_font(instance, font_size)
    }

    /// Shape text into glyphs, overwriting `shaped_text`.
    ///
    /// The `text` passed in must be the same as used for producing `analysis`.
    ///
    /// Shaping first partitions the text into [`Segment`]s, which are slices with a constant
    /// bidi level and script. You can also provide additional segment boundaries in [`FontSelector::next_shaping_boundary`].
    /// This should be used to split when shaping-relevant styles and properties change (e.g. font size and
    /// language).
    ///
    /// Each segment is then further split into 'font runs', which are maximal slices of the segment
    /// with a given font, resolved using [`FontSelector::select_font`].
    /// These font runs are shaped with the [`FontSelector::shape_options`], each producing one
    /// [`ShapedRun`][crate::ShapedRun].
    ///
    /// `char_style_indices` holds per-character style indices; these are copied onto
    /// [`Character`][super::Character`] and [`ShapedCluster`][super::ShapedCluster]. A shaped
    /// cluster's style index is that of its logically first constituent character.
    ///
    /// # Reshaping
    ///
    /// If `produce_safe_to_concat_flags` is `true`, shaping records which shaped clusters are [safe
    /// to concatenate before](super::ShapedCluster::is_safe_to_concat_before), and
    /// [`ShapedText::has_safe_to_concat_flags`] will be `true`. These flags can be used to perform
    /// bounded reshapes with the result remaining fully correct, but producing them increases
    /// shaping time under some fonts. Note that a font examining a neighboring character clears the
    /// flag, even if the resulting glyph or kerning was unaffected. For fonts like Roboto, that can
    /// result in entire lines needing reshaping. Reshaping from the nearest
    /// [`ShapedCluster::is_safe_to_break_before`](super::ShapedCluster::is_safe_to_break_before)
    /// cluster can be much cheaper, and almost always gives the same result.
    ///
    /// # Panics
    ///
    /// Panics under the conditions documented on the methods of [`FontSelector`].
    // Internally, we also use the term 'item' to refer to the span of text between two `next_shaping_boundary` calls.
    // This term is not used publicly, as it has no semantic meaning.
    // TODO: We instead intend to move that to `Analyzer`, so that we can actually reset segmentation, instead
    // of just forcing a boundary. E.g., three Regional Indicator Symbols with an item boundary after the first,
    // should let the second pair form a grapheme.
    pub fn shape_text(
        &mut self,
        text: &str,
        analysis: &Analysis,
        // TODO: rename to something like `user_data` (s.t. we don't assume it's a style per se).
        char_style_indices: &[u16],
        mut select_font: impl FontSelector,
        produce_safe_to_concat_flags: bool,
        shaped_text: &mut ShapedText,
    ) {
        shaped_text.clear();
        shaped_text.has_safe_to_concat_flags = produce_safe_to_concat_flags;
        shaped_text.reserve(text.len());

        let char_count: u32 = analysis.char_info().len().try_into().unwrap();
        debug_assert_eq!(
            char_style_indices.len(),
            char_count.try_into().unwrap(),
            "The number of character style indices must be equal to the character count"
        );

        let mut previous_item_end = 0;
        let mut itemizer = analysis.itemize(text);

        while previous_item_end < char_count {
            let item_end = select_font.next_shaping_boundary().unwrap_or(char_count);
            assert!(
                item_end > previous_item_end,
                "next_shaping_boundary return values must be strictly increasing"
            );
            assert!(
                item_end <= char_count,
                "next_shaping_boundary return values must be no greater than the total number of characters"
            );

            let mut is_item_start = true;
            loop {
                let segment = itemizer
                    .next(
                        #[inline(always)]
                        |text_range| text_range.char_range.end == item_end as usize,
                    )
                    .expect("A segment must be yielded, given items tile the full text exactly");

                if shape_segment(
                    self,
                    text,
                    &segment,
                    is_item_start,
                    &mut select_font,
                    analysis.char_info(),
                    char_style_indices,
                    shaped_text,
                )
                .is_err()
                {
                    // Abort on error. This happens iff `FontSelector::select_font` failed to return a
                    // font. By aborting we ensure `ShapedText` covers the source text contiguously (as
                    // we need a font to construct `ShapedRun`).
                    return;
                };

                debug_assert!(
                    segment.range.char_range.end <= item_end as usize,
                    "Segments must not span past the item."
                );
                if segment.range.char_range.end == item_end as usize {
                    break;
                }
                is_item_start = false;
            }

            previous_item_end = item_end;
        }
        debug_assert_eq!(
            shaped_text.characters().len(),
            char_count.try_into().unwrap(),
            "All characters must have been processed"
        );
    }
}

/// Shape one segment.
///
/// `is_item_start` is `true` iff the segment is the first of its item.
///
/// Returns `Err(())` if shaping should be aborted, which happens iff [`FontSelector::select_font`]
/// returned `None`.
fn shape_segment<S: FontSelector>(
    scx: &mut Shaper,
    text: &str,
    segment: &Segment,
    is_item_start: bool,
    select_font: &mut S,
    char_info: &[CharInfo],
    char_style_indices: &[u16],
    shaped_text: &mut ShapedText,
) -> Result<(), ()> {
    select_font.begin_segment(segment);

    let text_range = segment.range.byte_range;
    let char_range = segment.range.char_range;

    let segment_text = &text[text_range];

    // Only process current segment
    let segment_char_info = &char_info[char_range];
    let segment_char_style_indices = &char_style_indices[char_range];

    if segment_text.is_empty() {
        return Ok(()); // No clusters
    }

    let char_cluster = &mut scx.char_cluster;

    // Shaping inputs that are constant over the segment.
    let direction = if segment.bidi_level.is_rtl() {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    };
    let hb_script = script_to_harfrust(segment.script);

    // Shape a run of the segment with a single font, appending it to `shaped_text`.
    let mut shape_run = |select_font: &mut S, font: &FontInstance, range: TextRange| {
        let options = select_font.shape_options(segment, range, font.as_ref());
        let language = language_to_harfrust(options.language.as_ref());
        let run_len = (range.char_range.end - range.char_range.start) as u32;
        scx.features.clear();
        scx.features
            .extend(options.features.iter().map(|f| f.to_harfrust(run_len)));
        let face = cache::ShapeDataKey::new(font.font.data.id(), font.font.index);
        // Create harfrust font instance
        let base_font = scx.shape_data_cache.entry(face, || {
            let (data, _) = font.font.data.clone().into_raw_parts();
            // TODO: How do we want to handle errors like this?
            harfrust::Font::new(data, font.font.index).unwrap()
        });
        let instance = scx.shape_instance_cache.entry(
            cache::ShapeInstanceKey::new(
                font.font.data.id(),
                font.font.index,
                &font.synthesis,
                Some(options.variations),
            ),
            || {
                base_font
                    .instance_builder()
                    .variations(variations_iter(&font.synthesis, options.variations))
                    .build()
            },
        );

        let plan_key = harfrust::ShapePlanKey::new(instance, Some(hb_script), direction)
            .language(language.as_ref())
            .features(&scx.features);
        let (_, shaper_plan) = scx
            .shape_plan_cache
            // ShapePlanKey does not check that the right face is used.
            .entry(|(cached_face, plan)| face == *cached_face && plan_key.matches(plan))
            .or_insert_with(|| {
                let plan = harfrust::ShapePlan::new(
                    instance,
                    direction,
                    Some(hb_script),
                    language.as_ref(),
                    &scx.features,
                );
                (face, plan)
            });

        // Prepare harfrust buffer
        let buffer = &mut scx.buffer;
        buffer.clear();
        buffer.set_cluster_level(harfrust::ClusterLevel::MonotoneCharacters);
        buffer.set_flags(if shaped_text.has_safe_to_concat_flags {
            harfrust::BufferFlags::PRODUCE_UNSAFE_TO_CONCAT
        } else {
            harfrust::BufferFlags::empty()
        });

        // Use the entire run text including newlines.
        let run_text = &text[range.byte_range];
        buffer.reserve(run_text.len());
        for (i, ch) in run_text.chars().enumerate() {
            // Ensure that each cluster's index matches the index into `infos`. This is required
            // for efficient cluster lookup within `data.rs`.
            //
            // In other words, instead of using `buffer.push_str`, which iterates `run_text`
            // with `char_indices`, push each char individually via `.chars` with a cluster index
            // that matches its `infos` counterpart. This allows us to lookup `infos` via cluster
            // index in `data.rs`.
            buffer.push(ch.into(), i as u32);
        }

        buffer.set_pre_context(&text[..range.byte_range.start]);
        buffer.set_post_context(&text[range.byte_range.end..]);
        buffer.set_direction(direction);
        buffer.set_script(Some(hb_script));
        buffer.set_language(language);

        harfrust::shape(
            &harfrust::ShaperFont::new(instance),
            buffer,
            HarfShapeOptions::new()
                .plan(Some(shaper_plan))
                .features(&scx.features)
                .point_size(Some(options.point_size)),
        )
        .expect("buffer direction and script match the shape plan");

        shaped_text.push_run(
            text,
            range,
            segment,
            is_item_start,
            &options,
            char_info,
            char_style_indices,
            font,
            buffer,
            instance,
            &scx.features,
        );
    };

    // This is the run being accumulated, i.e., consecutive graphemes for which `select_font`
    // returns the same font, or a single inline object.
    let mut run: Option<(FontInstance, TextRange)> = None;
    let mut run_is_inline_object = false;

    // The segment's characters with their analysis data and style indices.
    let mut chars = segment_text
        .chars()
        .zip(segment_char_info)
        .zip(segment_char_style_indices)
        .map(|((ch, &info), &style_index)| (ch, info, style_index));

    // The lengths of the segment's graphemes in characters.
    let grapheme_lengths = segment_char_info
        .chunk_by(|_, info| !info.is_grapheme_start())
        .map(<[_]>::len);

    // The end of the previous grapheme.
    let mut byte_end = text_range.start;
    let mut char_end = char_range.start;

    for grapheme_length in grapheme_lengths {
        let (byte_start, char_start) = (byte_end, char_end);
        char_cluster.fill(chars.by_ref().take(grapheme_length), &mut byte_end);
        char_end += grapheme_length;
        let grapheme = TextRange {
            byte_range: (byte_start..byte_end).into(),
            char_range: (char_start..char_end).into(),
        };

        // An object is shaped as a run of its own, to ensure it becomes its own shaped cluster. It
        // doesn't need a font of its own, so it takes the current run's.
        let is_inline_object = char_info[char_start].is_inline_object();
        if is_inline_object && let Some((run_font, run_range)) = run.take() {
            shape_run(select_font, &run_font, run_range);
            run = Some((run_font, grapheme));
            run_is_inline_object = true;
            continue;
        }

        let font = select_font.select_font(segment, char_cluster).ok_or(())?;

        if let Some((run_font, run_range)) = &mut run
            && run_font.as_ref() == font
            && !run_is_inline_object
        {
            run_range.byte_range.end = byte_end;
            run_range.char_range.end = char_end;
        } else {
            // Release the borrow on `select_font` before calling `shape_run`.
            let font = FontInstance::from(font);
            if let Some((run_font, run_range)) = run.take() {
                // The font changed: shape the previous run.
                shape_run(select_font, &run_font, run_range);
            }
            run = Some((font, grapheme));
            run_is_inline_object = is_inline_object;
        }
    }
    if let Some((run_font, run_range)) = run {
        shape_run(select_font, &run_font, run_range);
    }

    Ok(())
}

#[inline]
fn variations_iter<'a>(
    synthesis: &'a parlance::Synthesis,
    item: &'a [FontVariation],
) -> impl Iterator<Item = harfrust::font::Variation> + 'a {
    synthesis
        .variation_settings()
        .map(|(tag, value)| harfrust::font::Variation {
            tag: harfrust::Tag::new(&tag.to_bytes()),
            value,
        })
        .chain(item.iter().map(|variation| harfrust::font::Variation {
            tag: harfrust::Tag::new(&variation.tag.to_bytes()),
            value: variation.value,
        }))
}

pub(crate) fn language_to_harfrust(language: Option<&Language>) -> Option<harfrust::Language> {
    language.and_then(|lang| lang.as_str().parse::<harfrust::Language>().ok())
}

pub(crate) fn script_to_harfrust(script: parlance::Script) -> harfrust::Script {
    harfrust::Script::from_iso15924_tag(harfrust::Tag::new(&script.to_bytes()))
        .unwrap_or(harfrust::Script::UNKNOWN)
}

/// Callbacks for [`Shaper::shape_text`].
///
/// [`Self::next_shaping_boundary`] is called first, then for each segment until that split:
/// - Shaping calls [`Self::begin_segment`],
/// - then [`Self::select_font`] is called to determine font run boundaries (maximal
///   spans with the same font).
/// - For each font run in the segment, [`Self::shape_options`] is used to get the options
///   for that run.
///
/// Note that there is no ordering guarantee between calls to `select_font` and `shape_options`.
// TODO: If/when we need greater guarantees about ordering between `shape_options` and `select_font`,
// we'll probably add an identifier you can associate between calls.
// TODO: this trait does more than select fonts, and should be renamed.
pub trait FontSelector {
    /// Returns the offset at which to next force a segment boundary. This is the index of the
    /// first character in the next segment.
    ///
    /// Segment boundaries are forced at these offsets (see [`Shaper::shape_text`]). This should
    /// be used to split when shaping-relevant properties change (such as font size,
    /// language, or font variations).
    ///
    /// Currently this method also forces grapheme boundaries; that behavior is likely to move
    /// elsewhere in the future.
    ///
    /// Returning the character count of the text, is the same as `None`, i.e. that the rest of the
    /// text does not change any shaping relevant properties.
    ///
    /// # Panics
    ///
    /// [`Shaper::shape_text`] panics if each offset is not strictly greater than the previous one, or if it's zero.
    /// The return value must also be no more than the character count of the text.
    fn next_shaping_boundary(&mut self) -> Option<u32> {
        None
    }

    /// Called when a new segment starts.
    ///
    /// This can be useful to inspect, e.g., the segment's script.
    fn begin_segment(&mut self, segment: &Segment) {
        let _ = segment;
    }

    /// Called once per character cluster within the current segment.
    ///
    /// A character cluster will usually be a grapheme, though if text direction or script changes
    /// mid-grapheme, it will be split over segments.
    ///
    /// Shaping is aborted if this returns `None`; [`ShapedText`] then contains a partial result.
    ///
    /// # Panics
    ///
    /// [`Shaper::shape_text`] panics if this returns a malformed font.
    // TODO: Is this partial result meaningful? Should we e.g. clear the ShapedText in that case?
    fn select_font(
        &mut self,
        segment: &Segment,
        cluster: &mut CharCluster,
    ) -> Option<FontInstanceRef<'_>>;

    /// Get the options to shape the given font run with.
    ///
    /// The run is within `segment`, and will be shaped with `font`.
    ///
    /// # Panics
    ///
    /// [`Shaper::shape_text`] panics if any feature in [`ShapeOptions::features`] has an empty or
    /// out-of-bounds [`RangedFeature::range`] (`end > run.char_range.end - run.char_range.start`).
    // TODO: we probably should allow users to pass in some data (like we allow passing
    // style_indices elsewhere), which we copy onto `ShapedRun`. That allows users to easily
    // correlate `ShapedRun`s with some data they themselves hold.
    //
    // This is potentially important for better correctness in `parley`: it itemizes based on
    // `nearly_eq` of shaping-relevant styles like font size, i.e., it should then read that item's
    // style to know the font size, even though it may be different for the run.
    // That is, for two `nearly_eq` but not bit equal values.
    fn shape_options(
        &mut self,
        segment: &Segment,
        run: TextRange,
        font: FontInstanceRef<'_>,
    ) -> ShapeOptions<'_>;
}
