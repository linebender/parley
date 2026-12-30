// Copyright 2021 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Context for layout.

use core::ops::Range;

use alloc::{vec, vec::Vec};

use fontique::FontId;
use parley_engine::{Analysis, Analyzer, InlineObject, LineBreakConfig, RangedFeature, Shaper};

use super::FontContext;
use super::builder::{BuilderOptions, RangedBuilder, StyleRunBuilder};
use super::resolve::tree::TreeStyleBuilder;
use super::resolve::{RangedStyleBuilder, ResolveContext, ResolvedStyle, StyleRun};
use super::style::{Brush, TextStyle};

use crate::builder::TreeBuilder;
use crate::inline_box::{FloatedBox, LayoutInlineBox};

/// Shared scratch space used when constructing text layouts.
///
/// This type is designed to be a global resource with only one per-application (or per-thread).
pub struct LayoutContext<B: Brush = [u8; 4]> {
    pub(crate) rcx: ResolveContext,
    pub(crate) style_table: Vec<ResolvedStyle<B>>,
    pub(crate) style_runs: Vec<StyleRun>,
    pub(crate) inline_boxes: Vec<LayoutInlineBox>,
    pub(crate) floated_boxes: Vec<FloatedBox>,
    pub(crate) shaping_splits: Vec<usize>,

    // Reusable text analysis
    pub(crate) analyzer: Analyzer,
    pub(crate) analysis: Analysis,
    pub(crate) line_break: Vec<(Range<usize>, LineBreakConfig)>,
    pub(crate) break_spaces: Vec<Range<usize>>,
    pub(crate) inline_objects: Vec<InlineObject>,

    // Reusable style builders (to amortise allocations)
    pub(crate) ranged_style_builder: RangedStyleBuilder<B>,
    pub(crate) tree_style_builder: TreeStyleBuilder<B>,

    /// Style index for each character, parallel to [`Analysis::char_info`].
    pub(crate) char_style_indices: Vec<u16>,
    pub(crate) features_scratch: Vec<RangedFeature>,
    pub(crate) scx: Shaper,

    /// Deferred fonts requested by layouts.
    ///
    /// This is kept between layouts. See [`Self::drain_font_requests`].
    pub(crate) font_requests: FontRequests,
}

impl<B: Brush> LayoutContext<B> {
    pub fn new() -> Self {
        Self {
            rcx: ResolveContext::default(),
            style_table: vec![],
            style_runs: vec![],
            inline_boxes: vec![],
            floated_boxes: vec![],
            shaping_splits: Vec::new(),
            inline_objects: vec![],
            analyzer: Analyzer::new(),
            analysis: Analysis::new(),
            line_break: Vec::new(),
            break_spaces: Vec::new(),
            ranged_style_builder: RangedStyleBuilder::default(),
            tree_style_builder: TreeStyleBuilder::default(),
            char_style_indices: vec![],
            features_scratch: Vec::new(),
            scx: Shaper::default(),
            font_requests: FontRequests::default(),
        }
    }

    fn resolve_style_set(
        &mut self,
        font_ctx: &mut FontContext,
        scale: f32,
        raw_style: &TextStyle<'_, '_, B>,
    ) -> ResolvedStyle<B> {
        self.rcx
            .resolve_entire_style_set(font_ctx, raw_style, scale)
    }

    /// Create a ranged style layout builder.
    ///
    /// Set `quantize` as `true` to have the layout coordinates aligned to pixel boundaries.
    /// That is the easiest way to avoid blurry text and to receive ready-to-paint layout metrics.
    ///
    /// For advanced rendering use cases you can set `quantize` as `false` and receive
    /// fractional coordinates. This ensures the most accurate results if you want to perform
    /// some post-processing on the coordinates before painting. To avoid blurry text you will
    /// still need to quantize the coordinates just before painting.
    ///
    /// Your should round at least the following:
    /// * Glyph run baseline
    /// * Inline box baseline
    ///   - `box.y = (box.y + box.height).round() - box.height`
    /// * Selection geometry's `y0` & `y1`
    /// * Cursor geometry's `y0` & `y1`
    ///
    /// Keep in mind that for the simple `f32::round` to be effective,
    /// you need to first ensure the coordinates are in physical pixel space.
    pub fn ranged_builder<'a>(
        &'a mut self,
        fcx: &'a mut FontContext,
        text: &'a str,
        scale: f32,
        quantize: bool,
    ) -> RangedBuilder<'a, B> {
        self.begin();

        let resolved_root_style = self.resolve_style_set(fcx, scale, &TextStyle::default());
        self.ranged_style_builder
            .begin(resolved_root_style, text.len());

        fcx.source_cache.prune(128, false);

        RangedBuilder {
            options: BuilderOptions::new(scale, quantize),
            lcx: self,
            fcx,
        }
    }

    /// Create a builder for constructing a layout from a style table and style runs.
    ///
    /// The builder expects you to provide:
    /// - styles as [`TextStyle`] values (via [`StyleRunBuilder::push_style`]);
    /// - **contiguous**, **non-overlapping** runs that cover the whole text, each referencing a
    ///   style (via [`StyleRunBuilder::push_style_run`]);
    /// - the text itself when finishing the build (via [`StyleRunBuilder::build`] or
    ///   [`StyleRunBuilder::build_into`]), so everything else can be pushed while the text is still
    ///   being produced.
    pub fn style_run_builder<'a>(
        &'a mut self,
        fcx: &'a mut FontContext,
        scale: f32,
        quantize: bool,
    ) -> StyleRunBuilder<'a, B> {
        self.begin();

        fcx.source_cache.prune(128, false);

        StyleRunBuilder {
            options: BuilderOptions::new(scale, quantize),
            lcx: self,
            fcx,
            cursor: 0,
        }
    }

    /// Create a tree style layout builder.
    ///
    /// Set `quantize` as `true` to have the layout coordinates aligned to pixel boundaries.
    /// That is the easiest way to avoid blurry text and to receive ready-to-paint layout metrics.
    ///
    /// For advanced rendering use cases you can set `quantize` as `false` and receive
    /// fractional coordinates. This ensures the most accurate results if you want to perform
    /// some post-processing on the coordinates before painting. To avoid blurry text you will
    /// still need to quantize the coordinates just before painting.
    ///
    /// Your should round at least the following:
    /// * Glyph run baseline
    /// * Inline box baseline
    ///   - `box.y = (box.y + box.height).round() - box.height`
    /// * Selection geometry's `y0` & `y1`
    /// * Cursor geometry's `y0` & `y1`
    ///
    /// Keep in mind that for the simple `f32::round` to be effective,
    /// you need to first ensure the coordinates are in physical pixel space.
    pub fn tree_builder<'a>(
        &'a mut self,
        fcx: &'a mut FontContext,
        scale: f32,
        quantize: bool,
        root_style: &TextStyle<'_, '_, B>,
    ) -> TreeBuilder<'a, B> {
        self.begin();

        let resolved_root_style = self.resolve_style_set(fcx, scale, root_style);
        self.tree_style_builder.begin(resolved_root_style);

        fcx.source_cache.prune(128, false);

        TreeBuilder {
            options: BuilderOptions::new(scale, quantize),
            lcx: self,
            fcx,
        }
    }

    /// Returns the identifiers of the [deferred fonts] layouts requested since the last call to
    /// this method.
    ///
    /// Later layouts can request the same fonts again, until their data is [supplied] or they are
    /// [unregistered].
    ///
    /// The fonts are from the [`FontContext`]s the layouts were built with. If you use this context
    /// with multiple font collections, call this method before switching to another one, so you know
    /// which collection to supply the fonts to.
    ///
    /// [deferred fonts]: fontique::Collection::register_deferred_font
    /// [supplied]: fontique::Collection::supply_deferred_font
    /// [unregistered]: fontique::Collection::unregister_font
    pub fn drain_font_requests(&mut self) -> impl Iterator<Item = FontId> + '_ {
        self.font_requests.0.drain(..)
    }

    fn begin(&mut self) {
        self.rcx.clear();
        self.style_table.clear();
        self.style_runs.clear();
        self.inline_boxes.clear();
        self.floated_boxes.clear();
        self.shaping_splits.clear();
    }
}

impl<B: Brush> Default for LayoutContext<B> {
    fn default() -> Self {
        Self::new()
    }
}

impl<B: Brush> Clone for LayoutContext<B> {
    fn clone(&self) -> Self {
        // There's no internal state that is visible except for font requests. The new clone hasn't
        // built any layouts that could have requested fonts, so nothing needs to be visible. Just
        // return a new instance.
        Self::new()
    }
}

/// The font requests, see [`LayoutContext::font_requests`].
#[derive(Default)]
pub(crate) struct FontRequests(Vec<FontId>);

impl FontRequests {
    /// Adds `id`, unless it is already requested.
    pub(crate) fn request(&mut self, id: FontId) {
        if !self.0.contains(&id) {
            self.0.push(id);
        }
    }
}
