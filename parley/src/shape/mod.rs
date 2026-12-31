// Copyright 2021 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Text shaping implementation using `harfrust`for shaping
//! and `icu` for text analysis.

use alloc::vec::Vec;
use parley_engine::shape::{CharCluster, Coverage};
use parley_engine::{Analysis, FontInstance, FontInstanceRef, RangedFeature, ShapeOptions, Shaper};

use super::layout::Layout;
use super::resolve::{ResolveContext, ResolvedStyle, StyleRun};
use super::style::{Brush, FontFeature};
use crate::FloatedBox;
use crate::context::FontRequests;
use crate::text_spacing_trim::push_trim_features;
use crate::{FontContext, FontData, Spacing};

use fontique::{self, Query, QueryCandidate, QueryFamily, QueryFont};
use parlance::{GenericFamily, Tag};

/// If these font features are passed to the shaper, optional ligatures are not applied.
///
/// Required ligation such as is common in cursive scripts' fonts is still applied.
///
/// Following [CSS Text 3 § 7.2][css-letter-spacing], pass these features if you are going to apply
/// something like `letter-spacing`. Unfortunately, that specification doesn't say which font
/// features specifically should be disabled. Here, we disable the OpenType features for "common",
/// "discretionary" and "historic" ligatures as given by [CSS Fonts 4 § 6.4][css-fonts-ligatures].
///
/// As of writing, this list matches Gecko. Blink additionally disables contextual alternates
/// (`calt`), but that's perhaps not desirable: disabling contextual alternates potentially makes
/// text render wrong.
///
/// [css-letter-spacing]: https://www.w3.org/TR/css-text-3/#letter-spacing-property
/// [css-fonts-ligatures]: https://www.w3.org/TR/css-fonts-4/#font-variant-ligatures-prop
const OPTIONAL_LIGATURES_OFF: [FontFeature; 4] = [
    FontFeature::new(Tag::new(b"liga"), 0),
    FontFeature::new(Tag::new(b"clig"), 0),
    FontFeature::new(Tag::new(b"dlig"), 0),
    FontFeature::new(Tag::new(b"hlig"), 0),
];

/// Push shaping boundaries at shaping-relevant style changes and at floated boxes onto
/// `shaping_splits`.
///
/// These boundaries ensure that our [`FontSelector`] has the opportunity to change shaping options
/// at these exact locations.
pub(crate) fn push_shaping_boundaries<B: Brush>(
    text: &str,
    styles: &[ResolvedStyle<B>],
    style_runs: &[StyleRun],
    floated_boxes: &[FloatedBox],
    shaping_splits: &mut Vec<usize>,
) {
    let mut style_runs = style_runs.iter().filter(|run| !run.range.is_empty());
    if let Some(first) = style_runs.next() {
        let mut item_style = &styles[usize::from(first.style_index)];
        for style_run in style_runs {
            let style = &styles[usize::from(style_run.style_index)];
            // TODO: we probably shouldn't itemize on word and letter spacing: we should just ensure
            // we don't ligate if they're non-zero.
            if style.font_size != item_style.font_size
                || style.locale != item_style.locale
                || style.font_variations != item_style.font_variations
                || style.font_features != item_style.font_features
                || style.letter_spacing != item_style.letter_spacing
                || style.word_spacing != item_style.word_spacing
            {
                shaping_splits.push(style_run.range.start);
                item_style = style;
            }
        }
    }
    // A floated box that is not at a character boundary gets no shaping boundary.
    let floated_boxes = floated_boxes.iter().map(|floated_box| floated_box.index);
    shaping_splits.extend(floated_boxes.filter(|&index| text.is_char_boundary(index)));
}

pub(crate) fn shape_text<'a, B: Brush>(
    rcx: &'a ResolveContext,
    fcx: &'a mut FontContext,
    styles: &'a [ResolvedStyle<B>],
    shaping_splits: &[usize],
    analysis: &Analysis,
    char_style_indices: &[u16],
    scx: &mut Shaper,
    text: &str,
    layout: &mut Layout<B>,
    features_scratch: &mut Vec<RangedFeature>,
    font_requests: &mut FontRequests,
) {
    let scale = layout.data.scale;

    // Do nothing if there is no text or styles (there should always be a default style)
    if text.is_empty() || styles.is_empty() {
        return;
    }

    let mut fq = fcx.collection.query(&mut fcx.source_cache);

    let font_selector = FontSelector::new(
        &mut fq,
        font_requests,
        rcx,
        styles,
        char_style_indices,
        analysis,
        features_scratch,
        scale,
    );

    scx.shape_text(
        text,
        analysis,
        char_style_indices,
        shaping_splits,
        font_selector,
        false,
        &mut layout.data.shaped_text,
    );

    for shaped_run_idx in 0..layout.data.shaped_text.runs().len() {
        let shaped_run = &layout.data.shaped_text.runs()[shaped_run_idx];
        let run_style_index = char_style_indices[shaped_run.range.char_range.start];
        let run_style = &styles[usize::from(run_style_index)];

        layout.data.process_shaped_run(
            shaped_run_idx,
            run_style,
            Spacing::new(
                run_style.word_spacing,
                run_style.letter_spacing,
                shaped_run.script,
            ),
            char_style_indices,
        );
    }
}

/// The font to use if a font query doesn't return any font candidates at all.
#[derive(Debug)]
enum LastResortFont {
    Unresolved,
    Resolved(FontInstance),
    Unavailable,
}

struct FontSelector<'a, 'b, B: Brush> {
    query: &'b mut Query<'a>,
    font_requests: &'b mut FontRequests,
    fonts_id: Option<usize>,
    rcx: &'a ResolveContext,
    styles: &'a [ResolvedStyle<B>],
    char_style_indices: &'b [u16],
    analysis: &'b Analysis,
    features_scratch: &'b mut Vec<RangedFeature>,
    scale: f32,
    /// Style index of the last cluster a font was selected for.
    style_index: u16,
    attrs: fontique::Attributes,

    /// Whether [`Self::query`] yields any font, cached.
    query_yields_font: Option<bool>,

    /// The font to use if [`Self::query`] doesn't return any font.
    last_resort_font: LastResortFont,
}

impl<'a, 'b, B: Brush> FontSelector<'a, 'b, B> {
    /// Construct a new `FontSelector`.
    ///
    /// If `query` ends up not returning a font for a query, the `last_resort_font` is returned
    /// instead.
    fn new(
        query: &'b mut Query<'a>,
        font_requests: &'b mut FontRequests,
        rcx: &'a ResolveContext,
        styles: &'a [ResolvedStyle<B>],
        char_style_indices: &'b [u16],
        analysis: &'b Analysis,
        features_scratch: &'b mut Vec<RangedFeature>,
        scale: f32,
    ) -> Self {
        let attrs = fontique::Attributes::default();

        Self {
            query,
            font_requests,
            fonts_id: None,
            rcx,
            styles,
            char_style_indices,
            analysis,
            features_scratch,
            scale,
            style_index: 0,
            attrs,
            query_yields_font: None,
            last_resort_font: LastResortFont::Unresolved,
        }
    }
}

impl<B: Brush> parley_engine::FontSelector for FontSelector<'_, '_, B> {
    fn begin_segment(&mut self, segment: &parley_engine::itemize::Segment) {
        let style_index = self.char_style_indices[segment.range.char_range.start];
        let style = &self.styles[usize::from(style_index)];
        self.query.set_fallbacks(fontique::FallbackKey::new(
            segment.script,
            style.locale.as_ref(),
        ));
        self.query_yields_font = None;
    }

    fn shape_options(
        &mut self,
        segment: &parley_engine::itemize::Segment,
        run: parley_engine::itemize::TextRange,
        _font: FontInstanceRef<'_>,
    ) -> ShapeOptions<'_> {
        let style = &self.styles[usize::from(self.char_style_indices[run.char_range.start])];
        let style_features = self.rcx.features(style.font_features).unwrap_or(&[]);

        let whole_run = (0..(run.char_range.end - run.char_range.start) as u32).into();
        self.features_scratch.clear();
        // Merge font features with letter-spacing ligature suppression.
        if style.letter_spacing != 0. && !segment.script.is_cursive() {
            self.features_scratch
                .extend(OPTIONAL_LIGATURES_OFF.iter().map(|&feature| RangedFeature {
                    feature,
                    range: whole_run,
                }));
        }
        // User-provided features override those we apply above.
        self.features_scratch
            .extend(style_features.iter().map(|&feature| RangedFeature {
                feature,
                range: whole_run,
            }));
        // TODO: Currently, we set `halt` for text-spacing-trim after the user's feature, meaning that
        // it overwrites any `halt` set in `FontFeatures`.
        // We've opened https://github.com/w3c/csswg-drafts/issues/15142 to get clarity here.
        // If fixing this, make sure the fix also applies to e.g. trim-start.
        push_trim_features(
            run.char_range,
            segment.bidi_level,
            self.analysis,
            self.styles,
            self.char_style_indices,
            self.features_scratch,
        );

        ShapeOptions {
            language: style.locale,
            font_size: style.font_size,
            // TODO: Keep the logical font size in `ResolvedStyle` instead of
            // dividing the scale back out.
            point_size: style.font_size / self.scale,
            features: self.features_scratch.as_slice(),
            variations: self.rcx.variations(style.font_variations).unwrap_or(&[]),
        }
    }

    fn select_font(
        &mut self,
        _segment: &parley_engine::itemize::Segment,
        cluster: &mut CharCluster,
    ) -> Option<FontInstanceRef<'_>> {
        let style_index = cluster.style_index();
        let is_emoji = cluster.is_emoji();

        if style_index != self.style_index || is_emoji || self.fonts_id.is_none() {
            self.style_index = style_index;
            let style = &self.styles[style_index as usize];

            let fonts_id = style.font_family.id();
            let fonts = self.rcx.stack(style.font_family).unwrap_or(&[]);
            let fonts = fonts.iter().copied().map(QueryFamily::Id);
            if is_emoji {
                use core::iter::once;
                let emoji_family = QueryFamily::Generic(GenericFamily::Emoji);
                self.query.set_families(fonts.chain(once(emoji_family)));
                self.fonts_id = None;
                self.query_yields_font = None;
            } else if self.fonts_id != Some(fonts_id) {
                self.query.set_families(fonts);
                self.fonts_id = Some(fonts_id);
                self.query_yields_font = None;
            }

            let attrs = fontique::Attributes {
                width: style.font_width,
                weight: style.font_weight,
                style: style.font_style,
            };
            if self.attrs != attrs {
                self.query.set_attributes(attrs);
                self.attrs = attrs;
                self.query_yields_font = None;
            }
        }

        // Fall back to the last-resort font if the query doesn't yield a font (with a charmap) at
        // all. This is checked before the actual query below due to lifetime issues. While this is
        // not *too* expensive, once the new borrow checker (Polonius) is stable, we could remove
        // this check and do the last-resort scan after the failed query:
        // <https://blog.rust-lang.org/2026/08/04/enabling-polonius-alpha-on-nightly/>.
        let query = &mut *self.query;
        let query_yields_font = *self.query_yields_font.get_or_insert_with(|| {
            let mut yields_font = false;
            query.matches_with(|candidate| match candidate {
                QueryCandidate::Font(font) if font.charmap().is_some() => {
                    yields_font = true;
                    fontique::QueryStatus::Stop
                }
                _ => fontique::QueryStatus::Continue,
            });
            yields_font
        });
        if !query_yields_font {
            // The query may yield deferred fonts. Request the one that likely covers the cluster
            // best, based on its `unicode-range`.
            let mut deferred_font = None;
            let mut best_coverage = Coverage::NONE;
            query.matches_with(|candidate| {
                if let QueryCandidate::Deferred(font) = candidate {
                    let coverage = deferred_font_coverage(font, cluster);
                    if coverage > best_coverage {
                        deferred_font = Some(font.id());
                        best_coverage = coverage;
                    }
                }
                if best_coverage.is_complete() {
                    fontique::QueryStatus::Stop
                } else {
                    fontique::QueryStatus::Continue
                }
            });
            if let Some(id) = deferred_font {
                self.font_requests.request(id);
            }

            if matches!(self.last_resort_font, LastResortFont::Unresolved) {
                if let Some(font) = any_font(self.query) {
                    self.last_resort_font = LastResortFont::Resolved(FontInstance {
                        font: FontData {
                            data: font.blob,
                            index: font.index,
                        },
                        synthesis: font.synthesis,
                    });
                } else {
                    self.last_resort_font = LastResortFont::Unavailable;
                }

                self.fonts_id = None;
            }

            return if let LastResortFont::Resolved(ref font) = self.last_resort_font {
                Some(font.as_ref())
            } else {
                None
            };
        }

        let mut selected_font = None;
        let mut best_coverage = Coverage::NONE;
        let mut deferred_font = None;
        let mut best_deferred_font_coverage = Coverage::NONE;

        self.query.matches_with(|candidate| {
            let font = match candidate {
                QueryCandidate::Font(font) => font,
                QueryCandidate::Deferred(font) => {
                    if !best_deferred_font_coverage.is_complete() {
                        let coverage = deferred_font_coverage(font, cluster);
                        if coverage > best_coverage.max(best_deferred_font_coverage) {
                            deferred_font = Some(font.id());
                            best_deferred_font_coverage = coverage;
                        }
                    }
                    return fontique::QueryStatus::Continue;
                }
            };
            // Only create the charmap if the character is the unicode range, as the the range check
            // is a lot cheaper than creating the charmap. That matters if families are split into
            // many subsets.
            let mut charmap = None;
            let coverage = cluster.calculate_coverage(|ch| {
                font.in_unicode_range(ch)
                    && charmap
                        .get_or_insert_with(|| font.charmap())
                        .as_ref()
                        .and_then(|charmap| charmap.map(ch))
                        // Any non-zero value indicates the existence of a glyph.
                        .is_some_and(|g| g != 0)
            });
            if let Some(None) = charmap {
                core::hint::cold_path();
                return fontique::QueryStatus::Continue;
            }
            if coverage > best_coverage {
                selected_font = Some(font);
                best_coverage = coverage;

                if coverage.is_complete() {
                    fontique::QueryStatus::Stop
                } else {
                    fontique::QueryStatus::Continue
                }
            } else {
                if selected_font.is_none() {
                    selected_font = Some(font);
                }
                fontique::QueryStatus::Continue
            }
        });

        // Only request the deferred font if we'd actually select it over the available fonts. It
        // may turn out not to be usable (e.g., it may not actually have glyphs for our characters,
        // or the user may not succeed in loading it and removes it). At that point, once we're back
        // here, it's possible another deferred font gets requested.
        if let Some(id) = deferred_font
            && best_deferred_font_coverage >= best_coverage
        {
            self.font_requests.request(id);
        }

        selected_font.map(|font| FontInstanceRef {
            data: &font.blob,
            index: font.index,
            synthesis: &font.synthesis,
        })
    }
}

/// Just query for any generic family's font from the font collection.
///
/// This sets generic families on `query`, so callers need to make sure to set families back again.
/// This returns `None` if it doesn't find any fonts, but note this only checks generic families.
///
/// This can be used to have a font at hand for shaping, in case more sophisticated font querying
/// returns no fonts.
fn any_font(query: &mut Query<'_>) -> Option<QueryFont> {
    let mut found = None;

    // Try the system's generic text families.
    //
    // At this point, the font itself doesn't really matter: we mostly just need any font to work
    // with. This has a cost, as it extends our query's candidate font families with all the generic
    // families registered on the system. A better future may be to allow users to register some
    // last resort in `fontique`, or pass it directly to `parley`.
    query.set_families([
        QueryFamily::Generic(GenericFamily::SansSerif),
        QueryFamily::Generic(GenericFamily::Serif),
        QueryFamily::Generic(GenericFamily::Monospace),
    ]);
    query.matches_with(
        #[inline]
        |candidate: QueryCandidate<'_>| {
            let QueryCandidate::Font(font) = candidate else {
                return fontique::QueryStatus::Continue;
            };
            found = Some(font.clone());
            fontique::QueryStatus::Stop
        },
    );

    found
}

/// Returns the deferred font's coverage of `cluster`, under the assumption it has glyphs for its
/// entire [`fontique::FontInfo::unicode_range`].
fn deferred_font_coverage(font: fontique::DeferredFont<'_>, cluster: &mut CharCluster) -> Coverage {
    let coverage = cluster.calculate_coverage(|ch| font.in_unicode_range(ch));
    if coverage.total == 0 {
        // Clusters without characters requiring coverage (like newlines) don't need any particular
        // font. Their coverage is `0/0`, which counts as complete, so returning `0/0` could cause
        // this deferred font to be requested and loaded even if no other text needs it. Returning
        // `Coverage::NONE` means those clusters never request a font.
        Coverage::NONE
    } else {
        coverage
    }
}
