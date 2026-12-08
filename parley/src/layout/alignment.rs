// Copyright 2024 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use super::BreakReason;
use super::spacing::{EffectiveSpacing, push_cluster_gaps};
use crate::data::LayoutData;
use crate::style::Brush;

/// Alignment of a layout.
#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Alignment {
    /// This is [`Alignment::Left`] for LTR text and [`Alignment::Right`] for RTL text.
    #[default]
    Start,
    /// This is [`Alignment::Right`] for LTR text and [`Alignment::Left`] for RTL text.
    End,
    /// Align content to the left edge.
    ///
    /// For alignment that should be aware of text direction, use [`Alignment::Start`] or
    /// [`Alignment::End`] instead.
    Left,
    /// Align each line centered within the container.
    Center,
    /// Align content to the right edge.
    ///
    /// For alignment that should be aware of text direction, use [`Alignment::Start`] or
    /// [`Alignment::End`] instead.
    Right,
    /// Justify each line by spacing out content.
    ///
    /// The last line of a paragraph is start-aligned instead, unless
    /// [`AlignmentOptions::last_line_alignment`] is set.
    Justify,
}

/// Additional options to fine tune alignment
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignmentOptions {
    /// If set to `true`, "end" and "center" alignment will apply even if the line contents are
    /// wider than the alignment width. If it is set to `false`, all overflowing lines will be
    /// [`Alignment::Start`] aligned.
    pub align_when_overflowing: bool,
    /// The alignment of the last line of each paragraph: the last line of the layout and every
    /// line that ends in an explicit line break. This corresponds to the CSS `text-align-last`
    /// property.
    ///
    /// If set to `None`, those lines use the alignment passed to [`Layout::set_alignment`], except that
    ///  [`Alignment::Justify`] falls back to [`Alignment::Start`]. This is the behavior of
    /// `text-align-last: auto`.
    ///
    /// [`Layout::set_alignment`]: crate::Layout::set_alignment
    pub last_line_alignment: Option<Alignment>,
}

#[expect(
    clippy::derivable_impls,
    reason = "Make default values explicit rather than relying on the implicit default value of bool"
)]
impl Default for AlignmentOptions {
    fn default() -> Self {
        Self {
            align_when_overflowing: false,
            last_line_alignment: None,
        }
    }
}

/// Align the layout. This applies to the full layout at a time, because the alignment implicitly
///  uses the widest width in the layout if no max advance was provided.
///
/// TODO: Evaluate whether aligning a line at a time might be faster (better cache locality?).
pub(crate) fn align<B: Brush>(layout: &mut LayoutData<B>) {
    let alignment = layout.alignment_setting;
    let options = layout.alignment_options;
    layout.alignment = Some(alignment);

    let is_rtl = layout.base_level.is_rtl();

    // Apply alignment to line items
    for line in &mut layout.lines {
        line.justification.amount_per_opportunity = 0.;

        let indent = line.metrics.indent;

        if is_rtl {
            // In RTL text, trailing whitespace is on the left. As we hang that whitespace, offset
            // the line to the left. Note: indent is not subtracted here because `free_space` below
            // already accounts for it.
            line.metrics.offset = -line.metrics.hanging_advance;
        } else {
            line.metrics.offset = indent;
        }

        // Compute free space.
        let line_width = line.metrics.inline_max_coord - line.metrics.inline_min_coord;
        let free_space = line_width - indent - line.metrics.advance + line.metrics.hanging_advance;

        if !options.align_when_overflowing && free_space <= 0.0 {
            if is_rtl {
                // In RTL text, right-align on overflow.
                line.metrics.offset += free_space;
            }
            continue;
        }

        let is_last_line = matches!(line.break_reason, BreakReason::None | BreakReason::Explicit);
        let line_alignment = if !is_last_line {
            alignment
        } else if let Some(last_line_alignment) = options.last_line_alignment {
            last_line_alignment
        } else if alignment == Alignment::Justify {
            Alignment::Start
        } else {
            alignment
        };

        match (line_alignment, is_rtl) {
            (Alignment::Left, _) | (Alignment::Start, false) | (Alignment::End, true) => {
                // Do nothing
            }
            (Alignment::Right, _) | (Alignment::Start, true) | (Alignment::End, false) => {
                line.metrics.offset += free_space;
            }
            (Alignment::Center, _) => {
                line.metrics.offset += free_space * 0.5;
            }
            (Alignment::Justify, _) => {
                // Justified alignment doesn't apply if the line overflows or if there are no
                // whitespace gaps to adjust. In that case, start-align, i.e., left-align for LTR
                // text and right-align for RTL text.
                if free_space <= 0.0 || line.num_justification_opportunities == 0 {
                    if is_rtl {
                        line.metrics.offset += free_space;
                    }
                    continue;
                }

                line.justification.amount_per_opportunity =
                    free_space / line.num_justification_opportunities as f32;
            }
        }
    }

    let mut cluster_gaps = core::mem::take(&mut layout.cluster_gaps);
    cluster_gaps.clear();
    for line in &layout.lines {
        if !line.has_spacing && line.justification.amount_per_opportunity == 0. {
            continue;
        }
        for item_idx in line.item_range {
            let item = &layout.line_items[item_idx];
            let spacing =
                EffectiveSpacing::new(layout.runs[item.index].spacing, line.justification);
            let gaps_start = (!item.removed && !spacing.is_zero()).then(|| {
                let gaps_start = cluster_gaps.len() as u32;
                push_cluster_gaps(
                    &mut cluster_gaps,
                    item.slice(layout),
                    spacing,
                    item.is_rtl(),
                    item.split_off_by_l1,
                );
                gaps_start
            });
            layout.line_items[item_idx].gaps_start = gaps_start;
        }
    }
    layout.cluster_gaps = cluster_gaps;
}
