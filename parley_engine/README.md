<div align="center">

# Parley Engine

**Low level text layout**

[![Latest published version.](https://img.shields.io/crates/v/parley_engine.svg)](https://crates.io/crates/parley_engine)
[![Documentation build status.](https://img.shields.io/docsrs/parley_engine.svg)](https://docs.rs/parley_engine)
[![Apache 2.0 or MIT license.](https://img.shields.io/badge/license-Apache--2.0_OR_MIT-blue.svg)](#license)
\
[![Linebender Zulip chat.](https://img.shields.io/badge/Linebender-%23parley-blue?logo=Zulip)](https://xi.zulipchat.com/#narrow/channel/205635-parley)
[![GitHub Actions CI status.](https://img.shields.io/github/actions/workflow/status/linebender/parley/ci.yml?logo=github&label=CI)](https://github.com/linebender/parley/actions)
[![Dependency staleness status.](https://deps.rs/crate/parley_engine/latest/status.svg)](https://deps.rs/crate/parley_engine)

</div>

<!-- We use cargo-rdme to update the README with the contents of lib.rs.
To edit the following section, update it in lib.rs, then run:
cargo rdme --workspace-project=parley_engine
Full documentation at https://github.com/orium/cargo-rdme -->

<!-- Intra-doc links used in lib.rs should be evaluated here.
See https://linebender.org/blog/doc-include/ for related discussion. -->
[`Analyzer`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Analyzer.html
[`Analysis`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Analysis.html
[`Shaper`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Shaper.html
[`ShapedText`]: https://docs.rs/parley_engine/latest/parley_engine/struct.ShapedText.html
[`Atom`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Atom.html
[crate::shape::ShapedCluster]: https://docs.rs/parley_engine/latest/parley_engine/shape/struct.ShapedCluster.html
[`DictionaryProvider`]: https://docs.rs/parley_engine/latest/parley_engine/trait.DictionaryProvider.html
[`parlance`]: https://docs.rs/parlance/latest/parlance/
[`alloc`]: https://doc.rust-lang.org/stable/alloc/
<!-- cargo-rdme start -->

Parley Engine provides low level APIs for shaping paragraphs of text.

### Usage

Use [`Analyzer`], [`Analysis`], [`Shaper`] and [`ShapedText`] to shape a paragraph of text into
glyphs. Correct reshaping of lines is in progress; in the meantime you can break text at
[`Atom`] or [`ShapedCluster`][crate::shape::ShapedCluster] boundaries.

Text analysis is performed before shaping, and the same source string must be passed to each
stage.

Higher-level users may prefer using [`parley`][parley], which uses this crate and implements
layout and styling.

```rust
struct Selector;

impl FontSelector for Selector {
    fn select_font(
        &mut self,
        _segment: &Segment,
        cluster: &mut CharCluster,
    ) -> Option<FontInstanceRef<'_>> {
        select_font_for(cluster)
    }

    fn shape_options(
        &mut self,
        _segment: &Segment,
        _run: TextRange,
        _font: FontInstanceRef<'_>,
    ) -> ShapeOptions<'_> {
        ShapeOptions {
            font_size: 16.0,
            point_size: 16.0,
            language: None,
            features: &[],
            variations: &[],
        }
    }
}

let mut analysis = Analysis::default();
let mut analyzer = Analyzer::default();
let mut shaped_text = ShapedText::default();
let mut shaper = Shaper::default();

let text = "The quick brown ثعلب jumps over the suffixal zygodactyl.";
let char_count = text.chars().count();
let char_style_indices = vec![0; char_count];

analyzer.analyze(text, &AnalysisOptions::default(), &mut analysis, &parley_engine::AnalysisDataSources::default());
shaper.shape_text(
    text,
    &analysis,
    &char_style_indices,
    Selector,
    false, // Don't produce safe-to-concat flags.
    &mut shaped_text,
);

// A line is the text between two character positions, and can start and end
// at any character. Here we break inside "ffi", which the font may have shaped
// into a single ligature glyph, and hyphenate it as "suf-fixal".
let break_char = text.chars().position(|c| c == 'f').unwrap() as u32 + 1;
let hyphen = Some(Edit::new(0, "-"));

let mut reshaper = Reshaper::default();
let mut reshaped_text = ReshapedText::new();

for (chars, end_edit) in [(0..break_char, hyphen), (break_char..char_count as u32, None)] {
    let (start, _) = reshaper.measure_start(text, &shaped_text, chars.start, None);
    let end = reshaper.measure_end(text, &shaped_text, chars.end, end_edit);
    let line = reshaper.line(text, &shaped_text, &start, &end);

    // The line's advance is that of the source clusters starting on it, plus
    // what reshaping changed. A line breaker compares this to the available
    // width for candidate line ends, such as the characters that have
    // `flags.is_soft_wrap_opportunity()`.
    let source_advance: f32 = shaped_text
        .shaped_clusters()
        .iter()
        .filter(|cluster| chars.contains(&cluster.chars_range().start))
        .map(|cluster| cluster.advance)
        .sum();
    std::dbg!(source_advance + line.advance_delta());

    let line = reshaper.push_line(text, &shaped_text, &line, &mut reshaped_text);

    // In logical order, the line consists of its reshaped start (if any), the
    // clusters it keeps from `shaped_text`, and its reshaped end (if any). The
    // kept clusters can span several runs.
    let reshaped_slice = |run| reshaped_text.run_slice(&shaped_text, run);
    let kept = line.source_shaped_clusters_range();
    let kept_slices = (0..shaped_text.runs().len() as u32).filter_map(|run| {
        let slice = shaped_text.run_slice(run);
        let run = slice.shaped_clusters_range();
        let clusters = run.start.max(kept.start)..run.end.min(kept.end);
        (!clusters.is_empty()).then(|| slice.narrow(clusters))
    });
    let slices = (line.start_run().map(reshaped_slice).into_iter())
        .chain(kept_slices)
        .chain(line.end_run().map(reshaped_slice));

    for slice in slices {
        // You can, for example, measure grapheme advances for hit-testing or
        // placing carets.
        for grapheme in slice.graphemes_start() {
            std::dbg!(grapheme);
        }

        // Or get glyphs for rendering (for simplicity, this iterates clusters
        // in logical order, but for rendering you'd want to reorder runs and
        // clusters according to their bidi level).
        for cluster in slice.shaped_clusters_range() {
            for glyph in slice.shaped_cluster_glyphs(cluster) {
                std::dbg!(glyph);
            }
        }
    }
}
```

## Features

The following crate [feature flags](https://doc.rust-lang.org/cargo/reference/features.html#dependency-features) are available:

- `std` (enabled by default): Get floating point functions from the standard library
  (likely using your target's libc).
- `libm`: Use floating point implementations from [libm][].
  This is useful for `no_std` environments.
  However, note that the `libm` crate is not as efficient as the standard library.
- `bytemuck`: Forwarded to [`parlance`][] which then implements traits from `bytemuck` on its types.
- `complex-scripts`: Enable dictionary-based line and word breaking for complex scripts (CJK, Thai, Khmer, Lao, Myanmar).
  When disabled, a lightweight segmenter is used that falls back to character-level breaks for those scripts.
  See [`DictionaryProvider`][] for full details.

At least one of `std` and `libm` is required; `std` overrides `libm`.
Note that Parley Engine requires that an allocator is available (i.e. it uses [`alloc`][]).

[parley]: https://docs.rs/parley/latest/parley/

[libm]: https://crates.io/crates/libm

<!-- cargo-rdme end -->

## Minimum supported Rust Version (MSRV)

This version of Parley Engine has been verified to compile with **Rust 1.96** and later.

Future versions of Parley Engine might increase the Rust version requirement.
It will not be treated as a breaking change and as such can even happen with small patch releases.

<details>
<summary>Click here if compiling fails.</summary>

As time has passed, some of Parley Engine's dependencies could have released versions with a higher Rust requirement.
If you encounter a compilation issue due to a dependency and don't want to upgrade your Rust toolchain, then you could downgrade the dependency.

```sh
# Use the problematic dependency's name and version
cargo update -p package_name --precise 0.1.1
```
</details>

## Community

Discussion of Parley Engine development happens in the [Linebender Zulip](https://xi.zulipchat.com/), specifically the [#parley channel](https://xi.zulipchat.com/#narrow/channel/205635-parley).
All public content can be read without logging in.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

## Contribution

Contributions are welcome by pull request.
The [Rust code of conduct] applies.
Please feel free to add your name to the [AUTHORS] file in any substantive pull request.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be licensed as above, without any additional terms or conditions.

[Rust code of conduct]: https://www.rust-lang.org/policies/code-of-conduct
[AUTHORS]: ../AUTHORS
