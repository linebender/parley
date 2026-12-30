// Copyright 2025 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![expect(missing_docs, reason = "Deferred")]
#![expect(missing_debug_implementations, reason = "Deferred")]

use core::cmp::Ordering;

use alloc::vec::Vec;
use icu_normalizer::properties::{
    CanonicalCombiningClassMap, CanonicalCombiningClassMapBorrowed, CanonicalComposition,
    CanonicalCompositionBorrowed, CanonicalDecomposition, CanonicalDecompositionBorrowed,
    Decomposed,
};
use icu_properties::props::GeneralCategory;
use parley_data::Properties;
use parley_emoji::{EmojiDFA, EmojiPresentationStyle, EmojiSegmentationCategory};

use crate::CharInfo;

static DECOMPOSITION: CanonicalDecompositionBorrowed<'static> = CanonicalDecomposition::new();
static COMPOSITION: CanonicalCompositionBorrowed<'static> = CanonicalComposition::new();
static COMBINING_CLASS: CanonicalCombiningClassMapBorrowed<'static> =
    CanonicalCombiningClassMap::new();

#[derive(Debug, Default)]
pub struct CharCluster {
    chars: Vec<Char>,
    map_len: u8,
    start: u32,
    end: u32,
    /// Whether UAX #15 normalization can change the cluster's characters. We cache this, as many
    /// clusters don't change (like base letters), which then keeps font fallback cheaper.
    normalizes: Option<bool>,
    /// The cluster as last normalized by [`Self::normalize`].
    normalized: Vec<Char>,
    emoji_presentation_style: EmojiPresentationStyle,
}

impl CharCluster {
    #[inline]
    pub fn range(&self) -> SourceRange {
        SourceRange {
            start: self.start,
            end: self.end,
        }
    }

    #[inline(always)]
    pub fn chars(&self) -> &[Char] {
        &self.chars
    }

    #[inline(always)]
    pub fn is_emoji(&self) -> bool {
        self.emoji_presentation_style.is_emoji()
    }
}

/// Source range of a cluster in code units.
#[derive(Copy, Clone)]
pub struct SourceRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Char {
    /// The character.
    pub ch: char,
    /// Whether the character
    pub is_control_character: bool,
    /// Whether a font must cover the character, see [`CharInfo::requires_font_coverage`].
    pub requires_font_coverage: bool,
    /// Indexes into the list of styles for the containing text run, to find the style applicable
    /// to this character.
    pub style_index: u16,
}

/// Whitespace class of a character.
///
/// All white space characters as defined
/// [by Unicode](https://www.unicode.org/Public/UCD/latest/ucd/PropList.txt) map to a variant of
/// this enum. The variants are based on the various sets of white space as in
/// [CSS Text 4][css-text-4].
///
/// A character maps to [`Whitespace::None`] if and only if that character's [`char::is_whitespace`]
/// is `false`.
///
/// [css-text-4]: https://www.w3.org/TR/css-text-4/
#[derive(Copy, Clone, PartialOrd, Ord, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Whitespace {
    /// Not white space.
    None = 0,

    /// Standard space.
    Space = 1,

    /// Non-breaking space (U+00A0).
    NoBreakSpace = 2,

    /// Ideographic space (U+3000).
    ///
    /// Note CSS Text 4 doesn't treat this space any differently from [`Self::OtherSpaceSeparator`],
    /// but some applications do.
    IdeographicSpace = 3,

    /// The Unicode "space separators" (category `Zs`), except for the standard space, non-breaking
    /// space and ideographic space.
    ///
    /// Applications may want to treat those three space separators differently from the general
    /// class of space separators.
    OtherSpaceSeparator = 4,

    /// Horizontal tab.
    Tab = 5,

    /// Newline (CR, LF, CRLF, LS, or PS).
    Newline = 6,

    /// Vertical tab, form feed and next line.
    ///
    /// These are Unicode `White_Space`, but CSS Text 4 § 4 says to treat them as visible glyphs.
    ///
    /// Note [`Self::Tab`] and some of [`Self::Newline`] are also in the Unicode `Cc` category.
    /// There are also `Cc` characters that aren't `White_Space` (those would be
    /// [`Whitespace::None`]).
    ControlWhitespace = 7,
    // NOTE: `GraphemeFlags` and `ShapedClusterFlags` store this in three bits. If you grow these
    // variants beyond eight, widen those fields.
}

impl Whitespace {
    #[inline]
    pub(crate) const fn from_char(c: char) -> Self {
        // See https://www.unicode.org/Public/UCD/latest/ucd/PropList.txt.
        match c {
            ' ' => Self::Space,
            '\u{00A0}' => Self::NoBreakSpace,
            '\u{3000}' => Self::IdeographicSpace,
            // Ogham space mark, en quad through hair space, narrow no-break space, medium
            // mathematical space.
            '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' => {
                Self::OtherSpaceSeparator
            }
            '\t' => Self::Tab,
            // Newline, carriage return, line separator, paragraph separator.
            '\n' | '\r' | '\u{2028}' | '\u{2029}' => Self::Newline,
            // Vertical tab, form feed, next line. These are `White_Space` that CSS says to render
            // as control characters.
            '\u{000b}' | '\u{000c}' | '\u{0085}' => Self::ControlWhitespace,
            _ => Self::None,
        }
    }

    /// The inverse of `whitespace as u8`. Panics on any other value.
    #[inline(always)]
    pub(crate) const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::None,
            1 => Self::Space,
            2 => Self::NoBreakSpace,
            3 => Self::IdeographicSpace,
            4 => Self::OtherSpaceSeparator,
            5 => Self::Tab,
            6 => Self::Newline,
            7 => Self::ControlWhitespace,
            _ => unreachable!(),
        }
    }

    /// Returns true for space or no break space.
    #[inline]
    pub fn is_space_or_nbsp(self) -> bool {
        matches!(self, Self::Space | Self::NoBreakSpace)
    }
}

/// A font's coverage of a character cluster.
///
/// This is the fraction `covered / total` of characters covered by a font. Coverages are ordered by
/// the value of the fraction (with `0 / 0` considered to be completely covered). Use, e.g.,
/// [`Self::cmp`] to compare coverages.
///
/// In the unlikely event there are more characters than this in the character cluster, the counts
/// are saturated to [`u8::MAX`].
#[derive(Copy, Clone, Eq, Debug)]
pub struct Coverage {
    /// The number of characters covered by the font.
    pub covered: u8,

    /// The number of characters counting towards coverage.
    pub total: u8,
}

impl Coverage {
    /// Zero coverage.
    ///
    /// Useful, for example, as a starting "best coverage," in case you're searching for a
    /// best-covering font.
    pub const NONE: Self = Self {
        covered: 0,
        total: u8::MAX,
    };

    /// All characters requiring font coverage are covered.
    ///
    /// A coverage compares equal to `COMPLETE` exactly when it is complete, see also
    /// [`Self::is_complete`].
    pub const COMPLETE: Self = Self {
        covered: u8::MAX,
        total: u8::MAX,
    };

    /// Returns `true` iff all characters are covered.
    #[inline(always)]
    #[must_use]
    pub fn is_complete(self) -> bool {
        self.covered >= self.total
    }
}

impl PartialEq for Coverage {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl PartialOrd for Coverage {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Coverage {
    /// Coverages are ordered by the value of the fraction `covered / total`.
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        // We check `is_complete` explicitly, such that fractions of `x / 0`, which are considered
        // complete, are ordered identically to other complete fractions. Cases other than those
        // with a denominator of 0 would have already been correctly ordered by value through the
        // cross-multiplication in the `(false, false)` arm, but note we now order all complete
        // fractions as `Ordering::Equal`.
        match (self.is_complete(), other.is_complete()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => (u16::from(self.covered) * u16::from(other.total))
                .cmp(&(u16::from(other.covered) * u16::from(self.total))),
        }
    }
}

impl CharCluster {
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.chars.clear();
        self.map_len = 0;
        self.start = 0;
        self.end = 0;
        self.normalizes = None;
        self.emoji_presentation_style = EmojiPresentationStyle::Default;
    }

    /// Returns the primary style index for the cluster.
    #[inline(always)]
    pub fn style_index(&self) -> u16 {
        self.chars[0].style_index
    }

    #[inline(always)]
    fn requires_font_coverage(ch: char) -> bool {
        crate::analysis::requires_font_coverage(ch, Properties::get(ch))
    }

    /// Normalizes the cluster into [`Self::normalized`], mostly following
    /// [UAX #15](https://www.unicode.org/reports/tr15/).
    ///
    /// This only decomposes into and composes to characters covered by `covers`. Returns whether
    /// anything changed. If not, [`Self::normalized`] is not meaningful.
    ///
    /// The goal here is to predict whether `harfrust`, using the font, can shape the cluster's
    /// characters or a canonically equivalent spelling of it, or produces `.notdef`s. Note
    /// `harfrust` itself normalizes internally, with slight departures from UAX #15. We try to
    /// match those departures, erring on the conservative side, i.e., under-reporting coverage.
    /// Over-reporting has higher risk of tofu.
    ///
    /// Note we pass `covers` as `dyn` here, keeping code size somewhat lower; the dispatch didn't
    /// measure slower (it's not that large relative to the other work here).
    fn normalize(&mut self, covers: &mut dyn FnMut(char) -> bool) -> bool {
        let is_mark = |c: &Char| {
            use GeneralCategory::{EnclosingMark, NonspacingMark, SpacingMark};
            let category = Properties::get(c.ch).general_category();
            matches!(category, NonspacingMark | SpacingMark | EnclosingMark)
        };
        let out = &mut self.normalized;
        out.clear();

        // `harfrust` doesn't decompose clusters that have a variation selector.
        let is_variation_selector = |c: &Char| Properties::get(c.ch).is_variation_selector();
        let decomposes = !self.chars.iter().any(is_variation_selector);
        let mut changed = false;
        for &c in &self.chars {
            if decomposes && Self::decompose(c, out, covers) {
                changed = true;
            } else {
                out.push(c);
            }
        }

        // Reorder each run of marks by combining class.
        for marks in out.chunk_by_mut(|_, b| COMBINING_CLASS.get_u8(b.ch) != 0) {
            // TODO: `harfrust` doesn't reorder runs of more than 32 marks, but still composes. We
            // just bail, which is probably fine. `harfrust` doesn't count the first mark, hence 33.
            if marks.len() > 32 {
                return false;
            }
            marks.sort_by_key(|c| COMBINING_CLASS.get_u8(c.ch));
        }

        // Compose each mark onto its "starter" (a character with combining class 0) in-place.
        // `out[..len]` is the result so far.
        let (mut starter, mut len) = (0, 0);
        for i in 0..out.len() {
            let cur = out[i];
            let class = COMBINING_CLASS.get_u8(cur.ch);
            if len > 0
                // `harfrust` only composes marks, except for Hangul where it also composes jamo. It
                // departs a bit from UAX #15 by only composing Hangul into a whole syllable.
                //
                // TODO: we expediently only compose marks. We could drop this condition to compose
                // as specified by UAX #15, but then we risk tofu as `harfrust` may not compose it.
                // Matching `harfrust` takes Hangul-specific machinery.
                && is_mark(&cur)
                // In UAX #15 marks can compose onto other marks, but only in Indic scripts.
                // `harfrust` doesn't compose those when it is using its shapers for Indic scripts.
                // We expediently never do. That can under-report coverage in the narrow case where
                // a font's layout tables don't have the Indic script, but the font does carry the
                // composed sign, but not the individual parts.
                && !is_mark(&out[starter])
                // UAX #15 doesn't compose onto a character if there's a mark of the same or higher
                // combining class in between.
                && (starter + 1 == len || COMBINING_CLASS.get_u8(out[len - 1].ch) < class)
                && let Some(ch) = COMPOSITION.compose(out[starter].ch, cur.ch)
                && covers(ch)
            {
                out[starter].ch = ch;
                out[starter].requires_font_coverage = Self::requires_font_coverage(ch);
                changed = true;
                continue;
            }
            out[len] = cur;
            len += 1;
            if class == 0 {
                starter = len - 1;
            }
        }
        out.truncate(len);
        changed
    }

    /// Pushes the decomposition of `c` onto `out`.
    ///
    /// This continues splitting pieces as long as the font has coverage for the decomposed pieces.
    /// Returns `true` iff at least one step of decomposition succeeded.
    fn decompose(c: Char, out: &mut Vec<Char>, covers: &mut dyn FnMut(char) -> bool) -> bool {
        let (a, b) = match DECOMPOSITION.decompose(c.ch) {
            // `harfrust` doesn't decompose these four Indic letters.
            _ if matches!(c.ch, '\u{0931}' | '\u{09DC}' | '\u{09DD}' | '\u{0B94}') => return false,
            Decomposed::Default => return false,
            Decomposed::Singleton(a) => (a, None),
            Decomposed::Expansion(a, b) => (a, Some(b)),
        };
        if b.is_some_and(|b| !covers(b)) {
            return false;
        }
        let part = |ch| Char {
            ch,
            requires_font_coverage: Self::requires_font_coverage(ch),
            ..c
        };
        if !Self::decompose(part(a), out, covers) {
            if !covers(a) {
                return false;
            }
            out.push(part(a));
        }
        out.extend(b.map(part));
        true
    }

    /// Calculate a candidate font's coverage of this character cluster.
    ///
    /// The callback `covers` should return whether the character is covered by the font under
    /// consideration. The coverage returned is the best coverage of the character cluster's
    /// characters, or the characters of canonically equivalent spellings (see
    /// <https://www.unicode.org/reports/tr15/>).
    ///
    /// No-break or fixed-width spaces also counts as covered if `covers` returns `true` for the
    /// regular space. The same holds for a non-breaking hyphen and hyphen.
    ///
    /// Coverages are ordered by how much of the cluster they cover, see [`Coverage`]. Note
    /// [`Coverage::total`] may be different from the count of [`Self::chars`], and may also differ
    /// between subsequent calls due to returning the best coverage of either the original
    /// characters or the normalized ones.
    pub fn calculate_coverage(&mut self, mut covers: impl FnMut(char) -> bool) -> Coverage {
        let coverage = Mapper {
            chars: &self.chars,
            map_len: self.map_len,
        }
        .coverage(&mut covers);
        if coverage.is_complete() {
            return coverage;
        }

        // See the performance note about this check on `CharCluster::normalizes`.
        if self.normalizes.is_none() {
            self.normalizes = Some(match *self.chars {
                // Many clusters are a single character, which can only change by decomposing.
                [c] => !matches!(DECOMPOSITION.decompose(c.ch), Decomposed::Default),
                _ => self.normalize(&mut |_| true),
            });
        }
        if self.normalizes == Some(true) && self.normalize(&mut covers) {
            let required = self.normalized.iter().filter(|c| c.requires_font_coverage);
            let normalized = Mapper {
                chars: &self.normalized,
                map_len: u8::try_from(required.count()).unwrap_or(u8::MAX),
            };
            return coverage.max(normalized.coverage(&mut covers));
        }
        coverage
    }

    /// Rebuilds `self` in-place using the existing allocation for the given grapheme.
    ///
    /// `chars` must yield the grapheme's characters with associated analysis info, and style index.
    ///
    /// `code_unit_offset_in_string` must be the byte offset of the grapheme's first character in the
    /// source string. When this method returns, its value is the byte offset just past the end of
    /// the grapheme in the source string.
    #[inline]
    pub(crate) fn fill(
        &mut self,
        chars: impl Iterator<Item = (char, CharInfo, u16)>,
        code_unit_offset_in_string: &mut usize,
    ) {
        // Reset cluster but keep allocation
        self.clear();

        let mut is_emoji = false;
        let mut map_len: u8 = 0;
        let mut emoji_dfa = EmojiDFA::new();
        let mut leading_is_emoji_presentation = false;
        let start = *code_unit_offset_in_string as u32;

        for (i, (ch, info, style_index)) in chars.enumerate() {
            *code_unit_offset_in_string += ch.len_utf8();
            is_emoji |= info.is_emoji_or_pictograph();

            if is_emoji {
                if i == 0 {
                    leading_is_emoji_presentation = info.is_emoji_presentation();
                }

                let category = EmojiSegmentationCategory::from_codepoint(
                    ch as u32,
                    info.is_emoji(),
                    info.is_emoji_presentation(),
                    info.is_emoji_modifier(),
                    info.is_emoji_modifier_base(),
                    info.is_region_indicator(),
                );

                emoji_dfa.step_record(category);
            }

            let requires_font_coverage = info.requires_font_coverage();
            if requires_font_coverage {
                map_len = map_len.saturating_add(1);
            }

            self.chars.push(Char {
                ch,
                requires_font_coverage,
                style_index,
                is_control_character: info.is_control(),
            });
        }

        // Finalize cluster metadata
        let end = *code_unit_offset_in_string as u32;
        self.map_len = map_len;
        self.start = start;
        self.end = end;

        if is_emoji {
            self.emoji_presentation_style =
                emoji_dfa.presentation_style(leading_is_emoji_presentation);
        }
    }
}

struct Mapper<'a> {
    chars: &'a [Char],
    map_len: u8,
}

impl<'a> Mapper<'a> {
    /// Returns the coverage of characters requiring font coverage.
    fn coverage(&self, covers: &mut impl FnMut(char) -> bool) -> Coverage {
        let mut mapped: u8 = 0;
        for c in self.chars.iter() {
            if c.requires_font_coverage
                && (covers(c.ch)
                    // `harfrust` renders these with another character's glyph if the font lacks
                    // the character.
                    //
                    // `harfrust` also shapes a missing ideographic space with a space glyph, but
                    // it's preferable to have those come from an actual CJK font (which may not be
                    // the first font in the stack).
                    || match c.ch {
                        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' => {
                            covers(' ')
                        }
                        '\u{2011}' => covers('\u{2010}'),
                        _ => false,
                    })
            {
                mapped = mapped.saturating_add(1);
            }
        }

        // If this assert is hit, some bookkeeping is wrong somewhere, but the returned coverage is
        // then simply considered to be complete.
        debug_assert!(
            mapped <= self.map_len,
            "Counted more covered characters than the number of characters we consider to require coverage."
        );

        Coverage {
            covered: mapped,
            total: self.map_len,
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use harfrust::{Buffer, Font, FontFuncs, GlyphId, ShapeOptions, ShaperFont};

    use crate::shape::Whitespace;

    use super::{Char, CharCluster, Coverage};

    const ROBOTO: &[u8] =
        include_bytes!("../../../parley_dev/assets/fonts/roboto_fonts/Roboto-Regular.ttf");

    /// A fake font that maps the characters in the string to `GlyphId::new(1)`.
    struct Has<'a>(&'a str);

    impl FontFuncs for Has<'_> {
        fn nominal_glyph(&self, _: &ShaperFont<'_, '_>, c: u32) -> Option<GlyphId> {
            let has = char::from_u32(c).is_some_and(|c| self.0.contains(c));
            has.then_some(GlyphId::new(1))
        }
    }

    /// Check we say a font covers a cluster exactly when `harfrust` shapes it without `.notdef`.
    #[test]
    fn coverage_matches_shaping() {
        // Tuples of the characters a font may have, and the clusters that we check for coverage.
        //
        // This tests every possible subset of the font's characters.
        let cases = [
            (
                "e\u{302}\u{323}\u{EA}\u{1EB9}\u{1EC7}",
                "\u{1EC7} e\u{302}\u{323} \u{EA}\u{323}",
            ),
            (
                "a\u{300}\u{301}\u{E0}\u{E1}",
                "a\u{300}\u{301} \u{E1}\u{300}",
            ),
            (
                "A\u{30A}\u{20DD}\u{C5}\u{212B}",
                "\u{212B} A\u{30A} A\u{20DD}\u{30A} \u{212B}\u{FE00} A\u{30A}\u{FE00}",
            ),
            ("\u{1100}\u{1161}\u{11A8}\u{AC00}\u{AC01}", "\u{AC01}"),
            ("\u{16D67}\u{16D68}", "\u{16D67}\u{16D67}"),
        ];
        let font = Font::new(ROBOTO.to_vec(), 0).unwrap();
        for (all, texts) in cases {
            for subset in 0..1_u32 << all.chars().count() {
                let has = all.chars().enumerate();
                let has = has.filter(|(i, _)| subset >> i & 1 != 0);
                let has: String = has.map(|(_, c)| c).collect();
                let funcs = Has(&has);
                let font = ShaperFont::new(&font).with_font_funcs(Some(&funcs));
                for text in texts.split(' ') {
                    let mut buffer = Buffer::new();
                    buffer.push_str(text);
                    buffer.guess_segment_properties();
                    harfrust::shape(&font, &mut buffer, ShapeOptions::new()).unwrap();
                    let shaped = buffer.glyph_infos().iter().all(|g| g.glyph_id != 0);

                    let mut cluster = CharCluster::default();
                    for ch in text.chars() {
                        let requires_font_coverage = CharCluster::requires_font_coverage(ch);
                        cluster.map_len += u8::from(requires_font_coverage);
                        cluster.chars.push(Char {
                            ch,
                            requires_font_coverage,
                            ..Char::default()
                        });
                    }
                    let coverage = cluster.calculate_coverage(|c| has.contains(c));
                    assert_eq!(coverage.is_complete(), shaped, "{text:?} with {has:?}");
                }
            }
        }
    }

    #[test]
    fn ordering() {
        assert!(Coverage::NONE < Coverage::COMPLETE);

        assert_eq!(
            Coverage {
                covered: 0,
                total: 0,
            },
            Coverage::COMPLETE
        );
        assert_eq!(
            Coverage {
                covered: 5,
                total: 5,
            },
            Coverage::COMPLETE
        );
        assert_eq!(
            Coverage {
                // `covered` is greater than `total`, which shouldn't be produced by us, but is
                // possible because `Coverage`'s fields are `pub`.
                covered: 3,
                total: 2,
            },
            Coverage::COMPLETE
        );
        assert_eq!(
            Coverage {
                covered: 255,
                total: 255,
            },
            Coverage::COMPLETE
        );

        assert!(
            Coverage {
                covered: 4,
                total: 5,
            } > Coverage::NONE
        );
        assert!(
            Coverage {
                covered: 4,
                total: 5,
            } < Coverage::COMPLETE
        );

        assert!(
            Coverage {
                covered: 254,
                total: 255,
            } > Coverage::NONE
        );
        assert!(
            Coverage {
                covered: 254,
                total: 255,
            } < Coverage::COMPLETE
        );
    }

    #[test]
    fn whitespace() {
        // Test all code points from `NUL` up to the last `White_Space` character as defined in
        // https://www.unicode.org/Public/UCD/latest/ucd/PropList.txt.
        for c in '\u{0000}'..='\u{3000}' {
            let ws = Whitespace::from_char(c);
            assert!(
                c.is_whitespace() && ws != Whitespace::None
                    || !c.is_whitespace() && ws == Whitespace::None,
                "`Whitespace` should encode exactly all of Unicode's `White_Space` characters."
            );
        }
    }
}
