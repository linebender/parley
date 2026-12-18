// Copyright 2025 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Text analysis.
//!
//! Analysis is performed prior to shaping and is independent of fonts, turning a `&str` into
//! [`Analysis`].

use alloc::vec::Vec;
use core::ops::Range;
use icu_provider::DataProvider;
use icu_segmenter::provider::{SegmenterDictionaryAutoV2, SegmenterDictionaryExtendedV2};

use icu_locale_core::{LanguageIdentifier, langid};
use icu_properties::props::{BidiMirroringGlyph, GeneralCategory, GraphemeClusterBreak, Script};
use icu_properties::{CodePointMapData, CodePointMapDataBorrowed};
use icu_segmenter::options::{
    LineBreakOptions, LineBreakStrictness, LineBreakWordOption, WordBreakInvariantOptions,
};
use icu_segmenter::{
    GraphemeClusterSegmenter, GraphemeClusterSegmenterBorrowed, LineSegmenter,
    LineSegmenterBorrowed, WordSegmenter,
};
use parlance::{BaseDirection, BidiLevel, LineBreak, WordBreak};
use parley_data::{Properties, TextSpacingTrimClass};

use crate::bidi;
use crate::break_overrides::LineBreakContext;
use crate::{AnalysisOptions, Analyzer, LineBreakConfig};

/// The result of [`Analyzer::analyze`].
#[derive(Debug, Default)]
pub struct Analysis {
    /// Info for each character.
    pub(crate) info: Vec<CharInfo>,

    /// Bidi level for each character, parallel to `info`.
    ///
    /// Empty if the text is all LTR.
    pub(crate) levels: Vec<BidiLevel>,

    /// The base bidi level of the paragraph of text.
    pub(crate) paragraph_level: BidiLevel,
}

impl Analysis {
    /// Create a reusable [`Analysis`].
    ///
    /// Pass this to [`Analyzer::analyze`].
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear the result while retaining capacity.
    pub(crate) fn clear(&mut self) {
        self.info.clear();
        self.levels.clear();
        self.paragraph_level = BidiLevel::new(0);
    }

    /// The per-character info in source order.
    #[inline(always)]
    pub fn char_info(&self) -> &[CharInfo] {
        &self.info
    }

    /// The bidi level for each character, parallel to [`Self::char_info`].
    ///
    /// Empty when the whole paragraph is left-to-right.
    #[inline(always)]
    pub fn bidi_levels(&self) -> &[BidiLevel] {
        &self.levels
    }

    /// The base bidi level of the paragraph of text.
    #[inline(always)]
    pub fn paragraph_level(&self) -> BidiLevel {
        self.paragraph_level
    }
}

// TODO: Properly document this crate's features, and point to this doc in the doc of [`complex-scripts`].
// See https://github.com/linebender/parley/issues/773
/// An external source of complex script dictionaries for line and word breaking in Parley.
///
/// Some scripts require complex context dependent analysis to find word and line breaks, as their writing
/// doesn't have inherent word breaks (compare with English, which uses spaces as word break and
/// soft wrap opportunities).
/// The scripts we support this analysis for are currently Chinese, Japanese, Khmer, Lao, Myanmar, and Thai (however,
/// this might change in patch releases).
/// We use [`icu_segmenter`] to determine those boundaries in these scripts; its analysis requires access to
/// somewhat large dictionaries for each supported language.
///
/// Parley supports providing these dictionaries in two ways:
/// - Through this trait (see [using the trait](#using-the-trait)).
/// - By enabling the `complex-scripts` cargo feature, which will compile these dictionaries into the binary instead.
///   Most users should prefer enabling that feature, as it will be more stable across Parley releases.
///
/// This trait allows providing these dictionaries externally (i.e. not in the binary).
/// One use case for this is where your application binary will be downloaded many times by each
/// user (perhaps due to updates), but the dictionaries can be cached.
/// You may also wish to avoid downloading any dictionaries your user's text does not use.
///
/// When an implementation of this trait is used, the compiled in (`complex-scripts`) dictionaries will never
/// be used, even if they cover a script not provided by the trait implementation.
///
/// # Using the trait
///
/// If you're using Parley, this can be used through layout builder's `set_dictionary_provider` method.
///
/// This trait is implemented for each type which has the [`icu_provider::DataProvider`] implementations needed
/// for word and line segmentation. We do not export this trait ourselves; you must instead depend on `icu_provider` directly.
/// You must also depend directly on `icu_segmenter`; Parley depends on a specific minor version of `icu_segmenter`, which your
/// dependency specification must be compatible with Parley's:
///
/// ```toml
/// icu_segmenter = "~2.4.0"
/// icu_provider = "2.4.0"
/// ```
///
/// Additionally, you should avoid the use of [`DeserializingBufferProvider`](https://docs.rs/icu_provider/latest/icu_provider/buf/struct.DeserializingBufferProvider.html),
/// as this would deserialise the dictionaries at the time of each layout. Our `external_dictionaries` example shows how
/// to create a caching typed provider instead.
/// If your underlying [`DataProvider`] implementations return an error except `IdentifierNotFound`, Parley Engine
/// will currently panic during text analysis.
///
/// Please note that if the dictionary for one of the scripts mentioned above is not provided,
/// word boundaries computed by Parley (as used for text selection) will not be valid. In that scenario, they
/// will be even worse than if neither the dictionary nor `complex-scripts` are not enabled. This is due to a bug in `icu_segmenter`.
///
/// # Note on LSTMs
///
/// `icu_segmenter` also supports using [LSTM models](https://docs.rs/icu_segmenter/2.4.0/icu_segmenter/struct.LineSegmenter.html#method.new_lstm)
/// for determining these boundaries. Parley doesn't currently support using these, but might in a future release.
/// If we do, your use of this trait may need to change; this would be in a breaking release of Parley. This is another
/// reason we recommend using `complex-scripts` instead, if your use case allows it.
pub trait DictionaryProvider:
    DataProvider<SegmenterDictionaryAutoV2> + DataProvider<SegmenterDictionaryExtendedV2>
{
}

impl<P: ?Sized> DictionaryProvider for P where
    P: DataProvider<SegmenterDictionaryAutoV2> + DataProvider<SegmenterDictionaryExtendedV2>
{
}

/// Provides runtime data needed for text analysis.
///
/// Currently, this only includes an optional [`DictionaryProvider`]
#[derive(Default)]
pub struct AnalysisDataSources<'a> {
    provider: Option<&'a dyn DictionaryProvider>,
}

impl core::fmt::Debug for AnalysisDataSources<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AnalysisDataSources")
            .field("external_dictionaries", &self.provider.is_some())
            .finish()
    }
}

impl<'a> AnalysisDataSources<'a> {
    /// Create a new `AnalysisDataSources` which will use `provider` for line and word segmentation.
    /// If not provided, the data compiled into the binary will be used instead (if present).
    ///
    /// See [`DictionaryProvider`] for full details.
    pub const fn new(provider: Option<&'a dyn DictionaryProvider>) -> Self {
        Self { provider }
    }

    /// Whether ICU4X has a word-segmentation dictionary for this script.
    ///
    /// If it does not, we need to apply UAX #29 Rule WB999 manually, because ICU4X does not.
    ///
    /// This is approximate, because ICU4X actually decides based on a table of code point ranges: e.g.,
    /// some Han characters do not get a dictionary check. That's only a problem if there's a run of
    /// repeated such characters, which is probably not too likely to be a problem in practice.
    ///
    /// If ICU4X does implement WB999 in the future, we can stop doing it manually (and this method can
    /// be removed).
    #[inline(always)]
    fn has_word_dictionary(&self, script: Script) -> bool {
        // We assume that if external dictionaries are provided, they cover this set of scripts.
        (self.provider.is_some() || cfg!(feature = "complex-scripts"))
            && matches!(
                script,
                Script::Han
                    | Script::Hiragana
                    | Script::Thai
                    | Script::Lao
                    | Script::Khmer
                    | Script::Myanmar
            )
    }

    #[inline(always)]
    pub(crate) fn properties(&self, c: char) -> Properties {
        Properties::get(c)
    }

    #[inline(always)]
    fn grapheme_segmenter(&self) -> GraphemeClusterSegmenterBorrowed<'_> {
        const { GraphemeClusterSegmenter::new() }
    }

    #[inline]
    fn word_segmenter(&self) -> WordSegmenter {
        if let Some(provider) = self.provider {
            let mut segmenter =
                WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default())
                    .static_to_owned();
            segmenter.load_dictionary_unstable(provider).unwrap();
            return segmenter;
        }
        #[cfg(feature = "complex-scripts")]
        {
            WordSegmenter::new_dictionary(WordBreakInvariantOptions::default()).static_to_owned()
        }
        #[cfg(not(feature = "complex-scripts"))]
        {
            const { WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default()) }
                .static_to_owned()
        }
    }

    #[inline]
    fn line_segmenter(&self, key: SegmenterKey) -> LineSegmenter {
        let options = Self::line_break_options(key);
        match self.provider {
            Some(provider) => {
                let mut segmenter =
                    LineSegmenter::new_for_non_complex_scripts(options).static_to_owned();
                segmenter.load_dictionary_unstable(provider).unwrap();
                segmenter
            }
            // `static_to_owned` only wraps the static references, so this does not allocate.
            None => line_segmenter_impl(options).static_to_owned(),
        }
    }

    fn line_break_options(key: SegmenterKey) -> LineBreakOptions<'static> {
        // We use Japanese arbitrarily; see `SegmenterKey::ja_zh`.
        static JA: LanguageIdentifier = langid!("ja");

        let mut opt = LineBreakOptions::default();
        opt.word_option = Some(key.word_option);
        opt.strictness = Some(key.strictness);
        opt.content_locale = key.ja_zh.then_some(&JA);
        opt
    }

    #[inline(always)]
    fn brackets(&self) -> CodePointMapDataBorrowed<'_, BidiMirroringGlyph> {
        const { CodePointMapData::new() }
    }
}

#[cfg(feature = "complex-scripts")]
#[inline(always)]
fn line_segmenter_impl(opt: LineBreakOptions<'_>) -> LineSegmenterBorrowed<'static> {
    LineSegmenter::new_dictionary(opt)
}

#[cfg(not(feature = "complex-scripts"))]
#[inline(always)]
fn line_segmenter_impl(opt: LineBreakOptions<'_>) -> LineSegmenterBorrowed<'static> {
    LineSegmenter::new_for_non_complex_scripts(opt)
}

/// The line segmenter configuration for a [`LineBreakConfig`].
///
/// Configurations which result in the same segmentation map to the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SegmenterKey {
    word_option: LineBreakWordOption,
    strictness: LineBreakStrictness,
    /// See [`LineBreakConfig::language`]; the only languages which impact segmentation are
    /// Chinese and Japanese. These impact it in the same way, and only under
    /// [`LineBreak::Normal`] and [`LineBreak::Loose`], so we only track whether one of them
    /// applies.
    ja_zh: bool,
}

impl SegmenterKey {
    const DEFAULT: Self = Self {
        word_option: LineBreakWordOption::Normal,
        strictness: LineBreakStrictness::Strict,
        ja_zh: false,
    };

    fn new(config: &LineBreakConfig) -> Self {
        let strictness = match config.line_break {
            LineBreak::Strict => LineBreakStrictness::Strict,
            LineBreak::Normal => LineBreakStrictness::Normal,
            LineBreak::Loose => LineBreakStrictness::Loose,
            // We add opportunities per grapheme ourselves.
            LineBreak::Anywhere => return Self::DEFAULT,
        };
        let word_option = match config.word_break {
            WordBreak::Normal => LineBreakWordOption::Normal,
            WordBreak::BreakAll => LineBreakWordOption::BreakAll,
            WordBreak::KeepAll => LineBreakWordOption::KeepAll,
        };
        let ja_zh = match strictness {
            LineBreakStrictness::Normal | LineBreakStrictness::Loose => config
                .language
                .is_some_and(|language| matches!(language.language(), "ja" | "zh")),
            _ => false,
        };
        Self {
            word_option,
            strictness,
            ja_zh,
        }
    }
}

/// Per-character analysis info.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CharInfo {
    /// The Unicode script this character belongs to.
    pub script: Script,
    /// The character's categorisation for `text-spacing-trim`.
    pub text_spacing_trim_class: TextSpacingTrimClass,
    flags: u16,
}

impl CharInfo {
    const VARIATION_SELECTOR_SHIFT: u16 = 0;
    const REGION_INDICATOR_SHIFT: u16 = 1;
    const CONTROL_SHIFT: u16 = 2;
    const EMOJI_OR_PICTOGRAPH_SHIFT: u16 = 3;
    const REQUIRES_FONT_COVERAGE_SHIFT: u16 = 4;
    const FORCE_NORMALIZE_SHIFT: u16 = 5;
    const GRAPHEME_START_SHIFT: u16 = 6;
    const WORD_BOUNDARY_SHIFT: u8 = 7;
    const SOFT_WRAP_OPPORTUNITY_SHIFT: u16 = 8;
    const EMOJI_SHIFT: u16 = 9;
    const EMOJI_PRESENTATION_SHIFT: u16 = 10;
    const EMOJI_MODIFIER_SHIFT: u16 = 11;
    const EMOJI_MODIFIER_BASE_SHIFT: u16 = 12;
    const INLINE_OBJECT_SHIFT: u16 = 13;
    const DEFAULT_IGNORABLE_SHIFT: u16 = 14;
    const BIDI_RESET_AT_LINE_END_SHIFT: u16 = 15;

    const VARIATION_SELECTOR_MASK: u16 = 1 << Self::VARIATION_SELECTOR_SHIFT;
    const REGION_INDICATOR_MASK: u16 = 1 << Self::REGION_INDICATOR_SHIFT;
    const CONTROL_MASK: u16 = 1 << Self::CONTROL_SHIFT;
    const EMOJI_OR_PICTOGRAPH_MASK: u16 = 1 << Self::EMOJI_OR_PICTOGRAPH_SHIFT;
    const REQUIRES_FONT_COVERAGE_MASK: u16 = 1 << Self::REQUIRES_FONT_COVERAGE_SHIFT;
    const FORCE_NORMALIZE_MASK: u16 = 1 << Self::FORCE_NORMALIZE_SHIFT;
    const GRAPHEME_START_MASK: u16 = 1 << Self::GRAPHEME_START_SHIFT;
    const WORD_BOUNDARY_MASK: u16 = 1 << Self::WORD_BOUNDARY_SHIFT;
    const SOFT_WRAP_OPPORTUNITY_MASK: u16 = 1 << Self::SOFT_WRAP_OPPORTUNITY_SHIFT;
    const EMOJI_MASK: u16 = 1 << Self::EMOJI_SHIFT;
    const EMOJI_PRESENTATION_MASK: u16 = 1 << Self::EMOJI_PRESENTATION_SHIFT;
    const EMOJI_MODIFIER_MASK: u16 = 1 << Self::EMOJI_MODIFIER_SHIFT;
    const EMOJI_MODIFIER_BASE_MASK: u16 = 1 << Self::EMOJI_MODIFIER_BASE_SHIFT;
    const INLINE_OBJECT_MASK: u16 = 1 << Self::INLINE_OBJECT_SHIFT;
    const DEFAULT_IGNORABLE_MASK: u16 = 1 << Self::DEFAULT_IGNORABLE_SHIFT;
    const BIDI_RESET_AT_LINE_END_MASK: u16 = 1 << Self::BIDI_RESET_AT_LINE_END_SHIFT;

    fn new(
        script: Script,
        is_variation_selector: bool,
        is_region_indicator: bool,
        is_control: bool,
        is_emoji_or_pictograph: bool,
        requires_font_coverage: bool,
        force_normalize: bool,
        is_grapheme_start: bool,
        is_word_boundary: bool,
        is_soft_wrap_opportunity: bool,
        is_emoji: bool,
        is_emoji_presentation: bool,
        is_emoji_modifier: bool,
        is_emoji_modifier_base: bool,
        is_default_ignorable: bool,
        is_bidi_reset_at_line_end: bool,
        text_spacing_trim_class: TextSpacingTrimClass,
    ) -> Self {
        Self {
            script,
            text_spacing_trim_class,
            flags: (is_variation_selector as u16) << Self::VARIATION_SELECTOR_SHIFT
                | (is_region_indicator as u16) << Self::REGION_INDICATOR_SHIFT
                | (is_control as u16) << Self::CONTROL_SHIFT
                | (is_emoji_or_pictograph as u16) << Self::EMOJI_OR_PICTOGRAPH_SHIFT
                | (requires_font_coverage as u16) << Self::REQUIRES_FONT_COVERAGE_SHIFT
                | (force_normalize as u16) << Self::FORCE_NORMALIZE_SHIFT
                | (is_grapheme_start as u16) << Self::GRAPHEME_START_SHIFT
                | (is_word_boundary as u16) << Self::WORD_BOUNDARY_SHIFT
                | (is_soft_wrap_opportunity as u16) << Self::SOFT_WRAP_OPPORTUNITY_SHIFT
                | (is_emoji as u16) << Self::EMOJI_SHIFT
                | (is_emoji_presentation as u16) << Self::EMOJI_PRESENTATION_SHIFT
                | (is_emoji_modifier as u16) << Self::EMOJI_MODIFIER_SHIFT
                | (is_emoji_modifier_base as u16) << Self::EMOJI_MODIFIER_BASE_SHIFT
                | (is_default_ignorable as u16) << Self::DEFAULT_IGNORABLE_SHIFT
                | (is_bidi_reset_at_line_end as u16) << Self::BIDI_RESET_AT_LINE_END_SHIFT,
        }
    }

    /// Whether this character is a variation selector.
    #[inline(always)]
    pub fn is_variation_selector(self) -> bool {
        self.flags & Self::VARIATION_SELECTOR_MASK != 0
    }

    /// Whether this character is a regional indicator symbol.
    #[inline(always)]
    pub fn is_region_indicator(self) -> bool {
        self.flags & Self::REGION_INDICATOR_MASK != 0
    }

    /// Whether this character is a control character.
    #[inline(always)]
    pub fn is_control(self) -> bool {
        self.flags & Self::CONTROL_MASK != 0
    }

    /// Returns whether the character has either of the `Emoji` or`Extended_Pictographic` properties.
    ///
    /// Parley Engine uses this to determine whether a character might be part of an Emoji, and so whether to do
    /// more stringent checks.
    ///
    /// [UTS #51]: https://www.unicode.org/reports/tr51/tr51-29.html#Emoji_Properties
    #[inline(always)]
    pub fn is_emoji_or_pictograph(self) -> bool {
        self.flags & Self::EMOJI_OR_PICTOGRAPH_MASK != 0
    }

    /// Whether this character has the `Emoji` property ([UTS #51][]).
    ///
    /// [UTS #51]: https://www.unicode.org/reports/tr51/tr51-29.html#Emoji_Properties
    #[inline(always)]
    pub fn is_emoji(self) -> bool {
        self.flags & Self::EMOJI_MASK != 0
    }

    /// Whether this character has the `Emoji_Presentation` property ([UTS #51][]), i.e. it is
    /// displayed as an emoji by default.
    ///
    /// [UTS #51]: https://www.unicode.org/reports/tr51/tr51-29.html#Emoji_Properties
    #[inline(always)]
    pub fn is_emoji_presentation(self) -> bool {
        self.flags & Self::EMOJI_PRESENTATION_MASK != 0
    }

    /// Whether this character has the `Emoji_Modifier` property ([UTS #51][]), i.e. it is a
    /// skin tone modifier.
    ///
    /// [UTS #51]: https://www.unicode.org/reports/tr51/tr51-29.html#Emoji_Properties
    #[inline(always)]
    pub fn is_emoji_modifier(self) -> bool {
        self.flags & Self::EMOJI_MODIFIER_MASK != 0
    }

    /// Whether this character has the `Emoji_Modifier_Base` property ([UTS #51][]), i.e. it can
    /// be followed by a skin tone modifier.
    ///
    /// [UTS #51]: https://www.unicode.org/reports/tr51/tr51-29.html#Emoji_Properties
    #[inline(always)]
    pub fn is_emoji_modifier_base(self) -> bool {
        self.flags & Self::EMOJI_MODIFIER_BASE_MASK != 0
    }

    /// Whether this character has the [`Default_Ignorable_Code_Point`] property.
    ///
    /// This property is used in Parley to disable letter-spacing for some atoms, matching Blink.
    ///
    /// [`Default_Ignorable_Code_Point`]: https://www.unicode.org/reports/tr44/#Default_Ignorable_Code_Point
    #[inline(always)]
    pub fn is_default_ignorable(self) -> bool {
        self.flags & Self::DEFAULT_IGNORABLE_MASK != 0
    }

    /// Whether according to [UAX #9 rule L1][l1], this character's bidi level should be reset to
    /// the paragraph's bidi level when it's part of whitespace that ends the line.
    ///
    /// This is based on the character's bidi class, and while these characters are mostly
    /// [`Whitespace`](`crate::shape::Whitespace`), the two sets are not identical. For example, a
    /// no-break space should not be reset, and isolate formatting characters are reset though
    /// they're not whitespace.
    ///
    /// [l1]: https://www.unicode.org/reports/tr9/#L1
    #[inline(always)]
    pub fn is_bidi_reset_at_line_end(self) -> bool {
        self.flags & Self::BIDI_RESET_AT_LINE_END_MASK != 0
    }

    /// Whether this characters counts towards a font's coverage in font selection.
    ///
    /// This is `false` for control characters, line and paragraph separators, and most
    /// [default ignorable][Self::is_default_ignorable] characters, which are not displayed when the
    /// font doesn't support them.
    #[inline(always)]
    pub fn requires_font_coverage(self) -> bool {
        self.flags & Self::REQUIRES_FONT_COVERAGE_MASK != 0
    }

    /// Whether this character should be normalized before glyph mapping during shaping.
    #[inline(always)]
    pub fn force_normalize(self) -> bool {
        self.flags & Self::FORCE_NORMALIZE_MASK != 0
    }

    /// Whether this character begins a grapheme cluster ([UAX #29 § 3][graphemes]).
    ///
    /// [graphemes]: https://www.unicode.org/reports/tr29/#Grapheme_Cluster_Boundaries
    #[inline(always)]
    pub fn is_grapheme_start(self) -> bool {
        self.flags & Self::GRAPHEME_START_MASK != 0
    }

    /// Whether there is a word boundary before this character ([UAX #29 § 4][words]).
    ///
    /// [words]: https://www.unicode.org/reports/tr29/#Word_Boundaries
    #[inline(always)]
    pub fn is_word_boundary(self) -> bool {
        self.flags & Self::WORD_BOUNDARY_MASK != 0
    }

    /// Whether there is a soft wrap opportunity before this character ([UAX #14][line-breaking]).
    ///
    /// Note mandatory breaks (like `\n`) are encoded as [`Whitespace`](crate::shape::Whitespace).
    ///
    /// [line-breaking]: https://www.unicode.org/reports/tr14/
    #[inline(always)]
    pub fn is_soft_wrap_opportunity(self) -> bool {
        self.flags & Self::SOFT_WRAP_OPPORTUNITY_MASK != 0
    }

    /// Whether this character stands in for an inline object.
    ///
    /// See [`AnalysisOptions::inline_objects`].
    #[inline(always)]
    pub fn is_inline_object(self) -> bool {
        self.flags & Self::INLINE_OBJECT_MASK != 0
    }
}

pub(crate) fn analyze_text(
    analyzer: &mut Analyzer,
    text: &str,
    options: &AnalysisOptions<'_>,
    analysis: &mut Analysis,
    data_sources: &AnalysisDataSources<'_>,
) {
    /// Turns the sparse, sorted, non-overlapping `options.line_break` into a contiguous sequence of
    /// `(range, segmenter key)` segments covering all of `text`.
    ///
    /// Any region not covered by an override takes the default configuration.
    struct DenseLineBreaks<'a> {
        line_break: &'a [(Range<usize>, LineBreakConfig)],
        /// Index of the next word break to emit.
        next: usize,
        /// Start of the next segment to emit.
        cursor: usize,
        text_len: usize,
    }

    impl<'a> DenseLineBreaks<'a> {
        fn new(line_break: &'a [(Range<usize>, LineBreakConfig)], text_len: usize) -> Self {
            Self {
                line_break,
                next: 0,
                cursor: 0,
                text_len,
            }
        }
    }

    impl Iterator for DenseLineBreaks<'_> {
        type Item = (Range<usize>, SegmenterKey);

        fn next(&mut self) -> Option<Self::Item> {
            if self.cursor >= self.text_len {
                return None;
            }

            // Ignore empty ranges.
            while self
                .line_break
                .get(self.next)
                .is_some_and(|(range, _)| range.is_empty())
            {
                self.next += 1;
            }

            match self.line_break.get(self.next) {
                // A gap before the next override: fill it with the default up to its start.
                Some((range, _)) if self.cursor < range.start => {
                    let segment = self.cursor..range.start;
                    self.cursor = range.start;
                    Some((segment, SegmenterKey::DEFAULT))
                }
                // At the next override: emit it.
                Some((range, config)) => {
                    self.cursor = range.end;
                    self.next += 1;
                    Some((range.start..range.end, SegmenterKey::new(config)))
                }
                // No overrides remain: fill the default to the end.
                None => {
                    let segment = self.cursor..self.text_len;
                    self.cursor = self.text_len;
                    Some((segment, SegmenterKey::DEFAULT))
                }
            }
        }
    }

    struct LineBreakSegmentIter<'a, I: Iterator> {
        text: &'a str,
        segments: I,
        char_indices: core::str::CharIndices<'a>,
        current_char: (usize, char),
        building_range_start: usize,
        previous_key: SegmenterKey,
        done: bool,
    }

    impl<'a, I> LineBreakSegmentIter<'a, I>
    where
        I: Iterator<Item = (Range<usize>, SegmenterKey)>,
    {
        fn new(text: &'a str, segments: I, first_segment: (Range<usize>, SegmenterKey)) -> Self {
            let mut char_indices = text.char_indices();
            let current_char_len = char_indices.next().unwrap();

            Self {
                text,
                segments,
                char_indices,
                current_char: current_char_len,
                building_range_start: first_segment.0.start,
                previous_key: first_segment.1,
                done: false,
            }
        }
    }

    impl<'a, I> Iterator for LineBreakSegmentIter<'a, I>
    where
        I: Iterator<Item = (Range<usize>, SegmenterKey)>,
    {
        type Item = (&'a str, SegmenterKey, bool);

        fn next(&mut self) -> Option<Self::Item> {
            if self.done {
                return None;
            }

            for (range, key) in self.segments.by_ref() {
                assert!(range.start < range.end, "Segments must not be empty");

                let style_start_index = range.start;
                let mut prev_char_index = self.current_char;

                // Find the character at the style boundary.
                while self.current_char.0 < style_start_index {
                    prev_char_index = self.current_char;
                    self.current_char = self.char_indices.next().unwrap();
                }

                let current_key = key;
                if self.previous_key == current_key {
                    continue;
                }

                // Produce one substring for each different segmenter key run
                let prev_size = prev_char_index.1.len_utf8();
                let size = self.current_char.1.len_utf8();

                let substring = &self.text[self.building_range_start..style_start_index + size];
                let result_style = self.previous_key;

                self.building_range_start = style_start_index - prev_size;
                self.previous_key = current_key;

                return Some((substring, result_style, false));
            }

            // Final segment
            self.done = true;
            let last_substring = &self.text[self.building_range_start..self.text.len()];
            Some((last_substring, self.previous_key, true))
        }
    }

    debug_assert!(
        options
            .grapheme_segmentation_resets
            .is_sorted_by(|a, b| a < b)
            && options
                .grapheme_segmentation_resets
                .iter()
                .all(|&index| text.is_char_boundary(index)),
        "Grapheme segmentation resets must be strictly ascending and on character boundaries of \
        the text"
    );

    if text.is_empty() {
        analyzer
            .bidi
            .resolve(core::iter::empty(), options.base_direction);
        analysis.paragraph_level = analyzer.bidi.base_level();
        return;
    }

    // Line boundaries (word break naming refers to the line boundary determination config).
    //
    // This breaks text into sequences with similar line boundary config (part of style
    // information).
    let mut segments = DenseLineBreaks::new(options.line_break, text.len());
    // `text` is non-empty (checked above), so there is always at least one segment.
    let first_segment = segments.next().unwrap();
    let contiguous_substrings = LineBreakSegmentIter::new(text, segments, first_segment);

    let mut global_offset = 0;
    let line_boundary_positions = &mut analyzer.line_boundary_positions;
    line_boundary_positions.clear();

    for (substring_index, (substring, segmenter_key, last)) in contiguous_substrings.enumerate() {
        let line_segmenter = data_sources.line_segmenter(segmenter_key);
        let segmenter = line_segmenter.as_borrowed();
        let line_boundaries_iter = segmenter.segment_str(substring);
        let mut substring_chars = substring.chars();
        if substring_index != 0 {
            global_offset -= substring_chars.next().unwrap().len_utf8();
        }
        // Runs are never empty and substrings after the first one start with one character from the
        // previous run (which we removed above), so at least one character remains.
        let last_len = substring_chars.next_back().unwrap().len_utf8();

        // Mark line boundaries (overriding word boundaries where present).
        for (index, pos) in line_boundaries_iter.enumerate() {
            // icu adds leading and trailing line boundaries, which we don't use.
            if index == 0 || pos == substring.len() {
                continue;
            }

            // For all but the last substring, we ignore line boundaries caused by the last
            // character, as this character is carried back from the next substring, and will be
            // accounted for there.
            if !last && pos == substring.len() - last_len {
                continue;
            }
            line_boundary_positions.push(pos + global_offset);
        }

        if !last {
            global_offset += substring.len() - last_len;
        }
    }

    // Collect boundary byte positions compactly
    let word_segmenter = data_sources.word_segmenter();
    let word_segmenter = word_segmenter.as_borrowed();
    let mut wb_iter = word_segmenter.segment_str(text).peekable();
    let grapheme_segmenter = data_sources.grapheme_segmenter();
    let mut gb_iter = grapheme_segmenter.segment_str(text).peekable();
    let mut gb_resets = options
        .grapheme_segmentation_resets
        .iter()
        .copied()
        .peekable();
    // The byte index `gb_iter` segments from (as we reset the segmenter at `gb_resets` positions).
    let mut gb_iter_offset = 0;

    // Merge boundaries - line takes precedence over word
    let mut lb_iter = line_boundary_positions.iter().copied().peekable();
    let mut prev_char = None;
    let mut prev_prev_char = None;
    // Whether the preceding character is a mandatory break.
    let mut prev_is_mandatory_linebreak = false;
    // Whether the preceding character is a break-space, i.e. a space, tab or ideographic space in
    // a `break_spaces` range.
    let mut prev_is_break_space = false;
    let mut break_spaces_iter = options.break_spaces.iter().peekable();
    let mut break_anywhere_iter = options
        .line_break
        .iter()
        .filter(|(_, config)| config.line_break == LineBreak::Anywhere)
        .map(|(range, _)| range)
        .peekable();
    let boundary_iter = text.char_indices().map(|(byte_pos, ch)| {
        let mut is_word = wb_iter.next_if_eq(&byte_pos).is_some();
        if gb_resets.next_if_eq(&byte_pos).is_some() {
            gb_iter_offset = byte_pos;
            gb_iter = grapheme_segmenter.segment_str(&text[byte_pos..]).peekable();
        }
        let is_grapheme_start = gb_iter.next_if_eq(&(byte_pos - gb_iter_offset)).is_some();
        let is_icu_line = lb_iter.next_if_eq(&byte_pos).is_some();
        let properties = data_sources.properties(ch);

        // For characters requiring a dictionary for deciding word boundaries, apply
        // UAX #29 Rule WB999 in case there's no dictionary (because ICU4X does not).
        if !is_word
            && is_grapheme_start
            && properties.needs_dictionary_word_break()
            && !data_sources.has_word_dictionary(properties.script())
        {
            is_word = true;
        }

        // CSS Text 4 § 4.3.1 `break-spaces`: a soft wrap opportunity exists after each preserved
        // space or tab (but never directly before a mandatory break, UAX #14 LB6).
        while break_spaces_iter
            .peek()
            .is_some_and(|range| range.end <= byte_pos)
        {
            _ = break_spaces_iter.next();
        }
        let after_break_space = prev_is_break_space;
        prev_is_break_space = break_spaces_iter
            .peek()
            .is_some_and(|range| range.contains(&byte_pos))
            && matches!(ch, ' ' | '\t' | '\u{3000}');

        while break_anywhere_iter
            .peek()
            .is_some_and(|range| range.end <= byte_pos)
        {
            _ = break_anywhere_iter.next();
        }
        let is_break_anywhere = break_anywhere_iter
            .peek()
            .is_some_and(|range| range.contains(&byte_pos));

        let is_mandatory_linebreak = properties.is_mandatory_linebreak();

        // We never have a soft wrap opportunity before a mandatory break (following UAX #14 LB6),
        // and we never have one right after a mandatory break: the mandatory break is handled
        // separately.
        let is_soft_wrap_opportunity = if is_mandatory_linebreak || prev_is_mandatory_linebreak {
            false
        } else {
            let mut opportunity = if is_break_anywhere {
                // `line-break: anywhere`: an opportunity around every grapheme.
                prev_char.is_some() && is_grapheme_start
            } else {
                is_icu_line || after_break_space
            };
            // Consumers can override soft wrap opportunities, except around a mandatory
            // break.
            if let (Some(prev), Some(lb_override)) = (prev_char, options.line_break_override) {
                let forced = lb_override(LineBreakContext {
                    before_before: prev_prev_char,
                    before: prev,
                    after: ch,
                });
                if let Some(forced) = forced {
                    opportunity = forced;
                }
            }
            opportunity
        };

        prev_prev_char = prev_char;
        prev_char = Some(ch);
        prev_is_mandatory_linebreak = is_mandatory_linebreak;

        (
            is_soft_wrap_opportunity,
            is_word,
            is_grapheme_start,
            ch,
            properties,
        )
    });

    let mut needs_bidi_resolution = false;

    analysis.info.reserve(text.len());
    for (is_soft_wrap_opportunity, is_word, is_grapheme_start, ch, properties) in boundary_iter {
        let script = properties.script();
        let grapheme_cluster_break = properties.grapheme_cluster_break();
        let bidi_class = properties.bidi_class();
        let general_category = properties.general_category();
        let is_emoji_or_pictograph = properties.is_emoji_or_pictograph();
        let is_variation_selector = properties.is_variation_selector();
        let is_region_indicator = properties.is_regional_indicator();

        let force_normalize = {
            // "Extend" break chars should be normalized first, with two exceptions
            if matches!(grapheme_cluster_break, GraphemeClusterBreak::Extend) &&
                    ch as u32 != 0x200C && // Is not a Zero Width Non-Joiner &&
                    !is_variation_selector
            {
                true
            } else {
                // All spacing mark break chars should be normalized first.
                matches!(grapheme_cluster_break, GraphemeClusterBreak::SpacingMark)
            }
        };

        needs_bidi_resolution |= bidi::needs_bidi_resolution(bidi_class);

        analysis.info.push(CharInfo::new(
            script,
            is_variation_selector,
            is_region_indicator,
            general_category == GeneralCategory::Control,
            is_emoji_or_pictograph,
            requires_font_coverage(ch, properties),
            force_normalize,
            is_grapheme_start,
            is_word,
            is_soft_wrap_opportunity,
            properties.is_emoji(),
            properties.is_emoji_presentation(),
            properties.is_emoji_modifier(),
            properties.is_emoji_modifier_base(),
            properties.is_default_ignorable(),
            bidi::is_reset_at_line_end(bidi_class),
            properties.text_spacing_trim_class(),
        ));
    }

    if !options.inline_objects.is_empty() {
        mark_inline_objects(text, options, data_sources, &mut analysis.info);
    }

    if needs_bidi_resolution || options.base_direction == BaseDirection::Rtl {
        analyzer.bidi.resolve(
            text.chars().map(|ch| {
                let bidi_class = data_sources.properties(ch).bidi_class();
                // TODO: maybe extend Properties to u64 to fit BidiMirroringGlyph
                let bracket = data_sources.brackets().get(ch);
                (ch, (bidi_class, bracket))
            }),
            options.base_direction,
        );
        core::mem::swap(&mut analysis.levels, &mut analyzer.bidi.levels);
        analysis.paragraph_level = analyzer.bidi.base_level();
    }
}

/// Mark the inline objects of `text` in `info` (see [`AnalysisOptions::inline_objects`]).
///
/// We assume inline objects are rare relative to normal text, so we make the choice to patch the
/// analysis of each inline object and of the character after it.
///
/// For the same reason this is marked `#[inline(never)]`: inflating the caller's body will probably
/// cost more on average than inlining would win.
#[inline(never)]
fn mark_inline_objects(
    text: &str,
    options: &AnalysisOptions<'_>,
    data_sources: &AnalysisDataSources<'_>,
    info: &mut [CharInfo],
) {
    const LEN: usize = '\u{FFFC}'.len_utf8();
    let is_mandatory = |ch| data_sources.properties(ch).is_mandatory_linebreak();

    // Between two objects, suppressing an opportunity wins.
    let combine = |a: Option<bool>, b: Option<bool>| match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        _ => a.or(b),
    };

    let mut char_index = 0;
    let mut counted_to = 0;
    for (i, object) in options.inline_objects.iter().enumerate() {
        let byte = object.text_byte_start;
        debug_assert!(
            text[byte..].starts_with('\u{FFFC}'),
            "An inline object must be a U+FFFC OBJECT REPLACEMENT CHARACTER, found none at byte {byte}"
        );
        char_index += text[counted_to..byte].chars().count();
        counted_to = byte;
        info[char_index].flags = info[char_index].flags & !CharInfo::REQUIRES_FONT_COVERAGE_MASK
            | CharInfo::INLINE_OBJECT_MASK;

        let break_before = match options.inline_objects[..i].last() {
            Some(previous) if previous.text_byte_start + LEN == byte => {
                combine(previous.break_after, object.break_before)
            }
            _ => object.break_before,
        };
        let break_after = match options.inline_objects.get(i + 1) {
            Some(next) if byte + LEN == next.text_byte_start => {
                combine(object.break_after, next.break_before)
            }
            _ => object.break_after,
        };

        // The object is a grapheme of its own, with soft wrap opportunities specified by its break
        // conditions.
        let mut before = text[..byte].chars().rev();
        let (before, before_before) = (before.next(), before.next());
        let after = text[byte + LEN..].chars().next();
        for (char_index, byte, [before_before, before, after], condition) in [
            (
                char_index,
                byte,
                [before_before, before, Some('\u{FFFC}')],
                break_before,
            ),
            (
                char_index + 1,
                byte + LEN,
                [before, Some('\u{FFFC}'), after],
                break_after,
            ),
        ] {
            let Some(info) = info.get_mut(char_index) else {
                continue;
            };
            info.flags |= CharInfo::GRAPHEME_START_MASK;
            let (Some(before), Some(after)) = (before, after) else {
                continue;
            };
            if is_mandatory(before) || is_mandatory(after) {
                continue;
            }
            let forced = options.line_break_override.and_then(|lb_override| {
                lb_override(LineBreakContext {
                    before_before,
                    before,
                    after,
                })
            });
            let is_break_anywhere = {
                let i = options
                    .line_break
                    .partition_point(|(range, _)| range.end <= byte);
                options.line_break.get(i).is_some_and(|(range, config)| {
                    range.contains(&byte) && config.line_break == LineBreak::Anywhere
                })
            };
            // Overrides take precedence, then the object's conditions, then the text's rules.
            let opportunity = forced
                .or(condition)
                .unwrap_or_else(|| info.is_soft_wrap_opportunity() || is_break_anywhere);
            info.flags = info.flags & !CharInfo::SOFT_WRAP_OPPORTUNITY_MASK
                | (opportunity as u16) << CharInfo::SOFT_WRAP_OPPORTUNITY_SHIFT;
        }
    }
}

/// All characters require font coverage except:
/// - Control characters, and line and paragraph separators
/// - Default ignorable characters, which are not displayed when unsupported
///   ([Unicode § 5.21.6][ignored]), with eight exceptions mirror from `HarfBuzz`. It shapes these
///   characters to glyphs from the font, so they need coverage. See
///   <https://github.com/harfbuzz/harfbuzz/blob/ae8e111455a430fc51e6abe1555435192ff5db7d/src/hb-unicode.hh#L128-L134>.
///
/// [ignored]: https://www.unicode.org/versions/Unicode18.0.0/core-spec/chapter-5/#G40095
#[inline(always)]
pub(crate) fn requires_font_coverage(ch: char, properties: Properties) -> bool {
    let is_hidden_when_unsupported = properties.is_default_ignorable()
        && !matches!(
            ch,
            '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}' | '\u{1BCA0}'..='\u{1BCA3}'
        );

    !is_hidden_when_unsupported
        && !matches!(
            properties.general_category(),
            GeneralCategory::Control
                | GeneralCategory::LineSeparator
                | GeneralCategory::ParagraphSeparator
        )
}

#[cfg(test)]
mod test {
    use alloc::vec::Vec;
    use icu_segmenter::WordSegmenter;
    use icu_segmenter::options::WordBreakInvariantOptions;

    /// For some characters, determining word boundaries requires a dictionary lookup.
    ///
    /// Without dictionaries, ICU4X reports such runs as being a single word. But note
    /// UAX #29 Rule WB999 says that, without a dictionary, there should be word boundaries.
    ///
    /// We do that patchup ourselves. Once this test starts failing, it's likely ICU4X now follows
    /// that rule, and we can drop the patchup (the code calling [`super::AnalysisDataSources::has_word_dictionary`]).
    /// Once that's the case, [`parley_data::Properties::needs_dictionary_word_break`] can also be
    /// dropped.
    #[test]
    fn icu4x_word_segmentation_patchup_required() {
        let segmenter =
            WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default());
        let breaks: Vec<_> = segmenter.segment_str("中文文本测试").collect();
        assert_eq!(breaks, &[0, 18]);
    }
}
