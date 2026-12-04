// Copyright 2025 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

// After you edit the crate's doc comment, run this command, then check README.md for any missing links
// cargo rdme --workspace-project=parley_engine

//! Parley Engine provides low level APIs for shaping paragraphs of text.
//!
//! ## Usage
//!
//! Use [`Analyzer`], [`Analysis`], [`Shaper`] and [`ShapedText`] to shape a paragraph of text into
//! glyphs. Correct reshaping of lines is in progress; in the meantime you can break text at
//! [`Atom`] or [`ShapedCluster`][crate::shape::ShapedCluster] boundaries.
//!
//! Text analysis is performed before shaping, and the same source string must be passed to each
//! stage.
//!
//! Higher-level users may prefer using [`parley`][parley], which uses this crate and implements
//! layout and styling.
//!
//! ```rust,no_run
//! # // We only compile this doctest because we don't have a font available.
//! # use parley_engine::{Analysis, AnalysisOptions, Analyzer, FontInstanceRef, FontSelector, ShapedText, ShapeOptions, Shaper};
//! # use parley_engine::shape::{CharCluster, Edit, ReshapedText, Reshaper};
//! # use parley_engine::itemize::{Segment, TextRange};
//! #
//! # fn select_font_for(_cluster: &mut CharCluster) -> Option<FontInstanceRef<'static>> {
//! #     unimplemented!()
//! # }
//! #
//! struct Selector;
//!
//! impl FontSelector for Selector {
//!     fn select_font(
//!         &mut self,
//!         _segment: &Segment,
//!         cluster: &mut CharCluster,
//!     ) -> Option<FontInstanceRef<'_>> {
//!         select_font_for(cluster)
//!     }
//!
//!     fn shape_options(
//!         &mut self,
//!         _segment: &Segment,
//!         _run: TextRange,
//!         _font: FontInstanceRef<'_>,
//!     ) -> ShapeOptions<'_> {
//!         ShapeOptions {
//!             font_size: 16.0,
//!             point_size: 16.0,
//!             language: None,
//!             features: &[],
//!             variations: &[],
//!         }
//!     }
//! }
//!
//! let mut analysis = Analysis::default();
//! let mut analyzer = Analyzer::default();
//! let mut shaped_text = ShapedText::default();
//! let mut shaper = Shaper::default();
//!
//! let text = "The quick brown ثعلب jumps over the suffixal zygodactyl.";
//! let char_count = text.chars().count();
//! let char_style_indices = vec![0; char_count];
//!
//! analyzer.analyze(text, &AnalysisOptions::default(), &mut analysis, &parley_engine::AnalysisDataSources::default());
//! shaper.shape_text(
//!     text,
//!     &analysis,
//!     &char_style_indices,
//!     Selector,
//!     false, // Don't produce safe-to-concat flags.
//!     &mut shaped_text,
//! );
//!
//! // You can create lines from any two character positions. Here we break inside "ffi", which the
//! // font may have shaped into a single ligature glyph, and hyphenate it as "suf-fixal".
//! let break_char = text.chars().position(|c| c == 'f').unwrap() as u32 + 1;
//! let hyphen = Some(Edit::new(0, "-"));
//!
//! let mut reshaper = Reshaper::default();
//! let mut reshaped_text = ReshapedText::new();
//!
//! for (chars, end_edit) in [(0..break_char, hyphen), (break_char..char_count as u32, None)] {
//!     let (start, _) = reshaper.measure_start(text, &shaped_text, chars.start, None);
//!     let end = reshaper.measure_end(text, &shaped_text, chars.end, end_edit);
//!     let line = reshaper.line(text, &shaped_text, &start, &end);
//!
//!     // The line's advance is that of its source shaped clusters plus what reshaping changed. You
//!     // could compare this to the available width.
//!     let source_advance: f32 = shaped_text
//!         .shaped_clusters()
//!         .iter()
//!         .filter(|cluster| chars.contains(&cluster.chars_range().start))
//!         .map(|cluster| cluster.advance)
//!         .sum();
//!     std::dbg!(source_advance + line.advance_delta());
//!
//!     let line = reshaper.push_line(text, &shaped_text, &line, &mut reshaped_text);
//!
//!     // In logical order, the line consists of its reshaped start, unchanged source shaped
//!     // clusters, and its reshaped end.
//!     let kept = line.source_shaped_clusters_range();
//!     let kept_slices = (0..shaped_text.runs().len() as u32).filter_map(|run| {
//!         let slice = shaped_text.run_slice(run);
//!         let run = slice.shaped_clusters_range();
//!         let clusters = run.start.max(kept.start)..run.end.min(kept.end);
//!         (!clusters.is_empty()).then(|| slice.narrow(clusters))
//!     });
//!     let reshaped_slice = |run| reshaped_text.run_slice(&shaped_text, run);
//!     let slices = (line.start_run().map(reshaped_slice).into_iter())
//!         .chain(kept_slices)
//!         .chain(line.end_run().map(reshaped_slice));
//!
//!     for slice in slices {
//!         // You can, for example, measure grapheme advances for hit-testing or placing carets.
//!         for grapheme in slice.graphemes_start() {
//!             std::dbg!(grapheme);
//!         }
//!
//!         // Or get glyphs for rendering (for simplicity, this iterates clusters in logical order,
//!         // but for rendering you'd want to reorder runs and clusters according to their bidi
//!         // level).
//!         for cluster in slice.shaped_clusters_range() {
//!             for glyph in slice.shaped_cluster_glyphs(cluster) {
//!                 std::dbg!(glyph);
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! # Features
//!
//! The following crate [feature flags](https://doc.rust-lang.org/cargo/reference/features.html#dependency-features) are available:
//!
//! - `std` (enabled by default): Get floating point functions from the standard library
//!   (likely using your target's libc).
//! - `libm`: Use floating point implementations from [libm][].
//!   This is useful for `no_std` environments.
//!   However, note that the `libm` crate is not as efficient as the standard library.
//! - `bytemuck`: Forwarded to [`parlance`][] which then implements traits from `bytemuck` on its types.
//! - `complex-scripts`: Enable dictionary-based line and word breaking for complex scripts (CJK, Thai, Khmer, Lao, Myanmar).
//!   When disabled, a lightweight segmenter is used that falls back to character-level breaks for those scripts.
//!   See [`DictionaryProvider`][] for full details.
//!
//! At least one of `std` and `libm` is required; `std` overrides `libm`.
//! Note that Parley Engine requires that an allocator is available (i.e. it uses [`alloc`][]).
//!
//! [parley]: https://docs.rs/parley/latest/parley/
//!
//! [libm]: https://crates.io/crates/libm

// LINEBENDER LINT SET - lib.rs - v5
// See https://linebender.org/wiki/canonical-lints/
// These lints shouldn't apply to examples.
#![warn(clippy::print_stdout, clippy::print_stderr)]
// Targeting e.g. 32-bit means structs containing usize can give false positives for 64-bit.
#![cfg_attr(target_pointer_width = "64", warn(clippy::trivially_copy_pass_by_ref))]
// END LINEBENDER LINT SET
#![cfg_attr(docsrs, feature(doc_cfg))]
#![no_std]

#[cfg(not(any(feature = "std", feature = "libm")))]
compile_error!("parley_engine requires either the `std` or `libm` feature to be enabled");

#[cfg(feature = "std")]
extern crate std;

extern crate alloc;

mod analysis;
mod analyzer;
mod bidi;
pub mod break_overrides;
mod glyph;
pub mod itemize;
mod lru_cache;
pub mod shape;

pub use linebender_resource_handle::FontData;
pub use parlance::{BaseDirection, NormalizedCoord, Synthesis};

pub use analysis::{Analysis, AnalysisDataSources, CharInfo, DictionaryProvider};
pub use analyzer::{AnalysisOptions, Analyzer, InlineObject, LineBreakConfig};
pub use glyph::Glyph;
pub use shape::atom::{Atom, Atoms, Grapheme, Graphemes, ShapedClusterGlyphs, ShapedSlice};
pub use shape::shaped_text::{FontMetrics, ShapedRun, ShapedText};
pub use shape::shaper::{FontInstance, FontInstanceRef, FontSelector, ShapeOptions, Shaper};
