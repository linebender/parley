// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use icu_properties::props::{EastAsianWidth, GeneralCategory};

/// Character categorisation for implementing CSS `text-spacing-trim`.
///
/// Follows [Text Spacing Trim Character Classes][classes] in CSS Text 4.
///
/// [classes]: https://drafts.csswg.org/css-text-4/#text-spacing-classes
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TextSpacingTrimClass {
    /// [Fullwidth opening punctuation](https://drafts.csswg.org/css-text-4/#fullwidth-opening-punctuation).
    FullwidthOpen = 1,
    /// Opening punctuation (from the general category Ps) not in [`Self::FullwidthOpen`].
    OtherOpen = 2,
    /// [Fullwidth closing punctuation](https://drafts.csswg.org/css-text-4/#fullwidth-closing-punctuation).
    FullwidthClose = 3,
    /// Closing punctuation (from the general category Pe) not in [`Self::FullwidthClose`].
    OtherClose = 4,
    /// [Fullwidth middle dot punctuation](https://drafts.csswg.org/css-text-4/#fullwidth-middle-dot-punctuation).
    FullwidthMiddleDot = 5,
    /// [Fullwidth dot punctuation](https://drafts.csswg.org/css-text-4/#fullwidth-dot-punctuation).
    ///
    /// To be treated as [`Self::FullwidthClose`] or [`Self::FullwidthMiddleDot`]
    /// [as appropriate](https://drafts.csswg.org/css-text-4/#ref-for-fullwidth-dot-punctuation%E2%91%A1).
    FullwidthDot = 6,
    /// [Fullwidth colon punctuation](https://drafts.csswg.org/css-text-4/#fullwidth-colon-punctuation).
    ///
    /// To be treated as [`Self::FullwidthClose`] or [`Self::FullwidthMiddleDot`] as appropriate.
    FullwidthColon = 7,
    /// Ideographic space (U+3000).
    IdeographicSpace = 8,

    /// Not relevant to trimming.
    Other = 0,
}

impl TextSpacingTrimClass {
    /// The number of bits needed to store a [`TextSpacingTrimClass`].
    pub(crate) const BITS: u32 = 4;

    /// <https://drafts.csswg.org/css-text-4/#text-spacing-classes>
    // Public so parley_data_gen can use it.
    #[doc(hidden)]
    pub fn classify(
        cp: u32,
        general_category: GeneralCategory,
        east_asian_width: EastAsianWidth,
    ) -> Self {
        // CJK Symbols and Punctuation block (U+3000..=U+303F) or East Asian Width `F`.
        let is_fullwidth =
            (0x3000..=0x303F).contains(&cp) || east_asian_width == EastAsianWidth::Fullwidth;

        let is_open = general_category == GeneralCategory::OpenPunctuation;
        if matches!(cp, 0x2018 | 0x201C) || (is_open && is_fullwidth) {
            return Self::FullwidthOpen;
        }
        if is_open {
            return Self::OtherOpen;
        }

        let is_close = general_category == GeneralCategory::ClosePunctuation;
        if matches!(cp, 0x2019 | 0x201D) || (is_close && is_fullwidth) {
            return Self::FullwidthClose;
        }
        if is_close {
            return Self::OtherClose;
        }

        match cp {
            0x00B7 | 0x2027 | 0x30FB => Self::FullwidthMiddleDot,
            0x3001 | 0x3002 | 0xFF0C | 0xFF0E => Self::FullwidthDot,
            0xFF1A | 0xFF1B => Self::FullwidthColon,
            0x3000 => Self::IdeographicSpace,
            _ => Self::Other,
        }
    }

    pub(crate) const fn from_bits(bits: u32) -> Self {
        match bits {
            0 => Self::Other,
            1 => Self::FullwidthOpen,
            2 => Self::OtherOpen,
            3 => Self::FullwidthClose,
            4 => Self::OtherClose,
            5 => Self::FullwidthMiddleDot,
            6 => Self::FullwidthDot,
            7 => Self::FullwidthColon,
            8 => Self::IdeographicSpace,
            _ => unreachable!(),
        }
    }
}
