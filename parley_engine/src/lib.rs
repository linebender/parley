// Copyright 2025 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

// After you edit the crate's doc comment, run this command, then check README.md for any missing links
// cargo rdme --workspace-project=parley_engine

//! Parley Engine provides low level APIs for shaping paragraphs of text.
//!
//! ## Usage
//!
//! Use [`Analyzer`] and [`Shaper`] to shape a paragraph of text into glyphs. When breaking that
//! text into lines, use [`Reshaper`][crate::shape::Reshaper] to reshape the edges of the lines.
//!
//! When reshaping, you can apply [`Edit`][crate::shape::Edit]s to insert or substitute text at a
//! break, for example to hyphenate the Dutch word "skiën" as "ski-en".
//!
//! Both [`ShapedText`] and [`ReshapedText`][crate::shape::ReshapedText] give out [`ShapedSlice`]s.
//! You can walk slices by [`Grapheme`] for caret movement, selection, and hit-testing; or walk
//! [`Atom`]s as the smallest typesetting spans that don't split graphemes or
//! [shaped clusters][crate::shape::ShapedCluster], such as ligatures.
//!
//! Higher-level users may prefer using [`parley`][parley], which uses this crate and implements
//! layout and styling.
//!
//! ```rust,no_run
//! # // We only compile this doctest because we don't have a font available.
//! # use parley_engine::{Analysis, AnalysisDataSources, AnalysisOptions, Analyzer, FontInstanceRef, FontSelector, ShapedText, ShapeOptions, Shaper};
//! # use parley_engine::shape::{CharCluster, Edit, ReshapedText, Reshaper};
//! # use parley_engine::itemize::{Segment, TextRange};
//! #
//! # struct Selector;
//! #
//! # impl FontSelector for Selector {
//! #     fn select_font(
//! #         &mut self,
//! #         _segment: &Segment,
//! #         _cluster: &mut CharCluster,
//! #     ) -> Option<FontInstanceRef<'_>> {
//! #         unimplemented!()
//! #     }
//! #
//! #     fn shape_options(
//! #         &mut self,
//! #         _segment: &Segment,
//! #         _run: TextRange,
//! #         _font: FontInstanceRef<'_>,
//! #     ) -> ShapeOptions<'_> {
//! #         unimplemented!()
//! #     }
//! # }
//! #
//! let mut analysis = Analysis::default();
//! let mut analyzer = Analyzer::default();
//! let mut shaped_text = ShapedText::default();
//! let mut shaper = Shaper::default();
//! let mut reshaped_text = ReshapedText::new();
//! let mut reshaper = Reshaper::default();
//!
//! let text = "The quick brown ثعلب jumps over the suffixal dog.";
//! let char_count = text.chars().count();
//!
//! analyzer.analyze(text, &AnalysisOptions::default(), &mut analysis, &AnalysisDataSources::default());
//! shaper.shape_text(
//!     text,
//!     &analysis,
//!     &vec![0; char_count], // A style index for each character.
//!     Selector,             // Your `FontSelector`, which chooses fonts and shaping options.
//!     false,                // Don't produce safe-to-concat flags.
//!     &mut shaped_text,
//! );
//!
//! // You can create lines from any two character positions. Here we break inside "ffi", which the
//! // font may have shaped into a single ligature glyph, and hyphenate it as "suf-fixal".
//! let break_char = text.chars().position(|c| c == 'f').unwrap() as u32 + 1;
//! let hyphen = Some(Edit::new(0, "-"));
//!
//! for (chars, end_edit) in [(0..break_char, hyphen), (break_char..char_count as u32, None)] {
//!     let (start, _) = reshaper.measure_start(text, &shaped_text, chars.start, None);
//!     let end = reshaper.measure_end(text, &shaped_text, chars.end, end_edit);
//!     let line = reshaper.line(text, &shaped_text, &start, &end);
//!     // How much reshaping changed the line's advance, which you could use to compare the line to
//!     // the available width.
//!     std::dbg!(line.advance_delta());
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
//!     let [start, end] = [line.start_run(), line.end_run()]
//!         .map(|run| run.map(|run| reshaped_text.run_slice(&shaped_text, run)));
//!
//!     for slice in start.into_iter().chain(kept_slices).chain(end) {
//!         // You can, for example, measure grapheme advances for hit-testing or placing carets.
//!         for grapheme in slice.graphemes_start() {
//!             std::dbg!(grapheme);
//!         }
//!
//!         // Or get glyphs for rendering. This walks in logical order; for rendering you'd reorder
//!         // runs and clusters according to their bidi level.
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
pub use shape::shaper::{
    FontInstance, FontInstanceRef, FontSelector, RangedFeature, ShapeOptions, Shaper,
};
