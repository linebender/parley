// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use alloc::vec::Vec;
use core::range::Range;

use parlance::{
    BidiLevel, FontFeature, Language, Tag, TextSpacingTrimAdjacent, TextSpacingTrimStart,
};
use parley_engine::shape::Edit;
use parley_engine::{Analysis, CharInfo, RangedFeature, TextSpacingTrimClass};

use crate::layout::LayoutData;
use crate::resolve::ResolvedStyle;
use crate::style::Brush;

const HALF_WIDTH: FontFeature = FontFeature::new(Tag::new(b"halt"), 1);
const FULL_WIDTH: FontFeature = FontFeature::new(Tag::new(b"halt"), 0);

pub(crate) fn line_start_trim<B: Brush>(
    data: &LayoutData<B>,
    run_idx: usize,
    char_index: u32,
    first_line: bool,
) -> Option<StartTrim> {
    let ch = data.shaped_text.characters().get(char_index as usize)?;
    if ch.text_spacing_trim_class != TextSpacingTrimClass::FullwidthOpen {
        return None;
    }
    let trim = data.styles[usize::from(ch.style_index)].text_spacing_trim;
    if trim.always || data.shaped_text.runs()[run_idx].bidi_level.is_rtl() {
        return None;
    }

    match trim.start {
        TextSpacingTrimStart::Trim => Some(StartTrim::Trim),
        TextSpacingTrimStart::SpaceFirst => (!first_line).then_some(StartTrim::Trim),
        TextSpacingTrimStart::Space => (!first_line
            // An an optimisation, we avoid reshaping if we can cheaply determine we
            // wouldn't have been trimmed.
            // (TODO: This feels a bit brittle - e.g. if there's a font which defaults to halfwidth
            // punctuation, where we'd maybe need to make it fullwidth explicitly using `fwid`?)
            && trim.adjacent == TextSpacingTrimAdjacent::Trim)
            .then_some(StartTrim::Space),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum StartTrim {
    Space,
    Trim,
}

impl StartTrim {
    pub(crate) fn edit(self) -> Edit<'static> {
        Edit::Features {
            chars: 1,
            features: match self {
                Self::Space => &[FULL_WIDTH],
                Self::Trim => &[HALF_WIDTH],
            },
        }
    }
}

/// Calculates the OpenType features to apply for [`parlance::TextSpacingTrimAdjacent`] (as well
/// as [`parlance::TextSpacingTrim::TRIM_ALL`]).
pub(crate) fn push_trim_features<B: Brush>(
    run_chars: Range<usize>,
    run_bidi_level: BidiLevel,
    analysis: &Analysis,
    styles: &[ResolvedStyle<B>],
    char_style_indices: &[u16],
    out: &mut Vec<RangedFeature>,
) {
    // The behaviour of trimming in RTL runs is not meaningfully defined by the spec (the semantics
    // become unclear around bidi mirroring - consider e.g. `：` which isn't mirrored).
    // We haven't found any evidence it's actually required, so skip it for now.
    if run_bidi_level.is_rtl() {
        return;
    }

    let char_info = analysis.char_info();
    let bidi_levels = analysis.bidi_levels();
    // The window of valid neighbours for text-spacing-trim in this run.
    // We don't allow inspecting neighbours over bidi boundaries, for similar reasons as above.
    let mut context_window = run_chars;
    if run_chars.start > 0
        && (bidi_levels.is_empty() || bidi_levels[run_chars.start - 1] == run_bidi_level)
    {
        context_window.start -= 1;
    }
    if run_chars.end < char_info.len()
        && (bidi_levels.is_empty() || bidi_levels[run_chars.end] == run_bidi_level)
    {
        context_window.end += 1;
    }

    let mut trim_start_index: Option<u32> = None;
    for char_index in run_chars.start..run_chars.end {
        let local = (char_index - run_chars.start) as u32;
        if should_trim(
            char_index,
            context_window,
            char_info,
            styles,
            char_style_indices,
        ) {
            trim_start_index.get_or_insert(local);
        } else if let Some(start) = trim_start_index.take() {
            out.push(RangedFeature {
                feature: HALF_WIDTH,
                range: (start..local).into(),
            });
        }
    }
    if let Some(start) = trim_start_index {
        out.push(RangedFeature {
            feature: HALF_WIDTH,
            range: (start..(run_chars.end - run_chars.start) as u32).into(),
        });
    }
}

fn should_trim<B: Brush>(
    char_index: usize,
    context_window: Range<usize>,
    char_info: &[CharInfo],
    styles: &[ResolvedStyle<B>],
    char_style_indices: &[u16],
) -> bool {
    let unresolved_class = char_info[char_index].text_spacing_trim_class;
    if !matches!(
        unresolved_class,
        TextSpacingTrimClass::FullwidthOpen
            | TextSpacingTrimClass::FullwidthClose
            | TextSpacingTrimClass::FullwidthMiddleDot
            | TextSpacingTrimClass::FullwidthDot
            | TextSpacingTrimClass::FullwidthColon
    ) {
        return false;
    }

    let style = &styles[usize::from(char_style_indices[char_index])];
    if style.text_spacing_trim.always {
        return true;
    }

    match style.text_spacing_trim.adjacent {
        TextSpacingTrimAdjacent::Space => return false,
        TextSpacingTrimAdjacent::Trim => {}
    }

    match resolve_class(unresolved_class, style.locale.as_ref()) {
        TextSpacingTrimClass::FullwidthOpen => {
            if char_index == context_window.start {
                return false;
            }
            // TODO: In theory, we should also skip variation selectors for finding the neighbours
            let prev_index = char_index - 1;
            let prev_style = &styles[usize::from(char_style_indices[prev_index])];
            let prev_class = resolve_class(
                char_info[prev_index].text_spacing_trim_class,
                prev_style.locale.as_ref(),
            );
            match prev_class {
                TextSpacingTrimClass::FullwidthClose => style.font_size <= prev_style.font_size,
                TextSpacingTrimClass::FullwidthOpen
                | TextSpacingTrimClass::OtherOpen
                | TextSpacingTrimClass::FullwidthMiddleDot
                | TextSpacingTrimClass::IdeographicSpace => true,
                TextSpacingTrimClass::OtherClose | TextSpacingTrimClass::Other => false,
                TextSpacingTrimClass::FullwidthDot | TextSpacingTrimClass::FullwidthColon => {
                    // Resolved in `resolve_class`
                    unreachable!()
                }
            }
        }
        TextSpacingTrimClass::FullwidthClose => {
            let next_index = char_index + 1;
            if next_index == context_window.end {
                return false;
            }
            let next_style = &styles[usize::from(char_style_indices[next_index])];
            let next_class = resolve_class(
                char_info[next_index].text_spacing_trim_class,
                next_style.locale.as_ref(),
            );
            match next_class {
                TextSpacingTrimClass::FullwidthOpen => style.font_size < next_style.font_size,
                TextSpacingTrimClass::FullwidthClose
                | TextSpacingTrimClass::OtherClose
                | TextSpacingTrimClass::FullwidthMiddleDot
                | TextSpacingTrimClass::IdeographicSpace => true,
                TextSpacingTrimClass::OtherOpen | TextSpacingTrimClass::Other => false,
                TextSpacingTrimClass::FullwidthDot | TextSpacingTrimClass::FullwidthColon => {
                    // Resolved in `resolve_class`
                    unreachable!()
                }
            }
        }
        _ => false,
    }
}

/// Resolves [`TextSpacingTrimClass::FullwidthDot`] and [`TextSpacingTrimClass::FullwidthColon`]
/// to the class they should be "considered" as.
///
/// We follow the table in <https://drafts.csswg.org/css-text-4/#text-spacing-classes>.
// TODO: Ideally, we should instead determine this by inspecting the glyphs in the font.
// That's a fair bit more complicated than this version, which we choose as a reasonable
// place on the fidelity-effort curve. Chrome does do the font inspection.
fn resolve_class(class: TextSpacingTrimClass, language: Option<&Language>) -> TextSpacingTrimClass {
    use TextSpacingTrimClass::{FullwidthClose, FullwidthColon, FullwidthDot, FullwidthMiddleDot};

    match class {
        FullwidthDot | FullwidthColon
            if let Some(lang) = language
                && lang.language() == "zh" =>
        {
            // This is a pretty dubious heuristic, but is intended to be temporary
            // until we do font inspection. The CSS spec notes that the convention
            // isn't particularly commonly followed for Chinese fonts anyway.
            let is_likely_traditional_chinese = matches!(
                (lang.script(), lang.region()),
                (Some("Hant"), _) | (None, Some("TW" | "HK" | "MO"))
            );
            if is_likely_traditional_chinese {
                FullwidthMiddleDot
            } else {
                FullwidthClose
            }
        }
        // We blindly guess that content in non-Chinese languages should follow the Japanese/Korean convention.
        FullwidthDot => FullwidthClose,
        FullwidthColon => FullwidthMiddleDot,
        _ => class,
    }
}
