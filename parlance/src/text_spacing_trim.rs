// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

/// Control over CJK punctuation, corresponding to the CSS [`text-spacing-trim`] property.
///
/// This trims punctuation from the fullwidth form (spaced) into the halfwidth form (trimmed),
/// following the typographical rules defined by CSS.
///
/// [`text-spacing-trim`]: https://drafts.csswg.org/css-text-4/#text-spacing-trim-property
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSpacingTrim {
    /// Trim all fullwidth punctuation unconditionally (CSS `trim-all`).
    TrimAll,
    /// Trim based on line position and neighboring punctuation.
    Contextual {
        /// Configures fullwidth opening punctuation at line starts.
        start: TextSpacingTrimStart,
        /// Configures collapsing between fullwidth punctuation characters.
        adjacent: TextSpacingTrimAdjacent,
        /// Configures fullwidth closing punctuation at line ends.
        end: TextSpacingTrimEnd,
    },
}

impl Default for TextSpacingTrim {
    fn default() -> Self {
        // TODO: For the moment, we haven't implemented the `start`/`end` modes in
        // Parley yet, so SPACE_ALL maintains current behaviour.
        // CSS specifies that the initial should be NORMAL, but its caveats suggests
        // that a better default without being constrained by existing content is:
        // - trim-start trim-adjacent allow-end; OR
        // - trim-start trim-adjacent trim-end
        // Setting trim-end apparently can cause issues whilst editing text: https://github.com/w3c/csswg-drafts/issues/9521.
        // As such, once this is fully implemented, we'll switch the default to:
        // Self::Contextual { start: TextSpacingTrimStart::Trim, adjacent: TextSpacingTrimAdjacent::Trim, end: TextSpacingTrimEnd::Allow }
        Self::SPACE_ALL
    }
}

impl TextSpacingTrim {
    /// Do not trim any punctuation (CSS `space-all`).
    pub const SPACE_ALL: Self = Self::Contextual {
        start: TextSpacingTrimStart::Space,
        adjacent: TextSpacingTrimAdjacent::Space,
        end: TextSpacingTrimEnd::Space,
    };
    /// CSS `normal`, but note the caveat [in the spec](https://drafts.csswg.org/css-text-4/#valdef-text-spacing-trim-normal).
    pub const NORMAL: Self = Self::Contextual {
        start: TextSpacingTrimStart::Space,
        adjacent: TextSpacingTrimAdjacent::Trim,
        end: TextSpacingTrimEnd::Allow,
    };
    /// Trim adjacent punctuation and punctuation at line starts and ends (CSS `trim-both`).
    pub const TRIM_BOTH: Self = Self::Contextual {
        start: TextSpacingTrimStart::Trim,
        adjacent: TextSpacingTrimAdjacent::Trim,
        end: TextSpacingTrimEnd::Trim,
    };
    /// Trim all fullwidth punctuation unconditionally (CSS `trim-all`).
    pub const TRIM_ALL: Self = Self::TrimAll;

    /// Create a contextual trimming configuration from its line start, between pairs, and
    /// line end rules.
    pub const fn new(
        start: TextSpacingTrimStart,
        adjacent: TextSpacingTrimAdjacent,
        end: TextSpacingTrimEnd,
    ) -> Self {
        Self::Contextual {
            start,
            adjacent,
            end,
        }
    }
}

/// Trimming of opening punctuation at line starts. See [`TextSpacingTrim`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSpacingTrimStart {
    /// Set full-width (CSS `space-start`).
    Space,
    /// Set half-width (CSS `trim-start`).
    Trim,
    /// Set full-width on the first line of each paragraph, half-width on wrapped lines
    /// (CSS `space-first`).
    SpaceFirst,
}

/// Trimming of adjacent punctuation within a line. See [`TextSpacingTrim`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSpacingTrimAdjacent {
    /// Set full-width (CSS `space-adjacent`).
    Space,
    /// Collapse spacing between adjacent punctuation (CSS `trim-adjacent`).
    Trim,
}

/// Trimming of closing punctuation at line ends. See [`TextSpacingTrim`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSpacingTrimEnd {
    /// Set full-width (CSS `space-end`).
    Space,
    /// Set half-width (CSS `trim-end`).
    Trim,
    /// Set half-width only if needed to fit on the line, before justification (CSS `allow-end`).
    Allow,
}
