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
[`ShapedSlice`]: https://docs.rs/parley_engine/latest/parley_engine/struct.ShapedSlice.html
[`Atom`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Atom.html
[`Grapheme`]: https://docs.rs/parley_engine/latest/parley_engine/struct.Grapheme.html
[crate::shape::Reshaper]: https://docs.rs/parley_engine/latest/parley_engine/shape/struct.Reshaper.html
[crate::shape::Edit]: https://docs.rs/parley_engine/latest/parley_engine/shape/struct.Edit.html
[crate::shape::ReshapedText]: https://docs.rs/parley_engine/latest/parley_engine/shape/struct.ReshapedText.html
[crate::shape::ShapedCluster]: https://docs.rs/parley_engine/latest/parley_engine/shape/struct.ShapedCluster.html
[`DictionaryProvider`]: https://docs.rs/parley_engine/latest/parley_engine/trait.DictionaryProvider.html
[`parlance`]: https://docs.rs/parlance/latest/parlance/
[`alloc`]: https://doc.rust-lang.org/stable/alloc/
<!-- cargo-rdme start -->

Parley Engine provides low level APIs for shaping paragraphs of text.

### Usage

Use [`Analyzer`] and [`Shaper`] to shape a paragraph of text into glyphs. When breaking that
text into lines, use [`Reshaper`][crate::shape::Reshaper] to reshape the edges of the lines.

When reshaping, you can apply [`Edit`][crate::shape::Edit]s to insert or substitute text at a
break, for example to hyphenate the Dutch word "skiën" as "ski-en".

Both [`ShapedText`] and [`ReshapedText`][crate::shape::ReshapedText] give out [`ShapedSlice`]s.
You can walk slices by [`Grapheme`] for caret movement, selection, and hit-testing; or walk
[`Atom`]s as the smallest typesetting spans that don't split graphemes or
[shaped clusters][crate::shape::ShapedCluster], such as ligatures.

Higher-level users may prefer using [`parley`][parley], which uses this crate and implements
layout and styling.

```rust
let mut analysis = Analysis::default();
let mut analyzer = Analyzer::default();
let mut shaped_text = ShapedText::default();
let mut shaper = Shaper::default();
let mut reshaped_text = ReshapedText::new();
let mut reshaper = Reshaper::default();

let text = "The quick brown ثعلب jumps over the suffixal dog.";
let char_count = text.chars().count();

analyzer.analyze(text, &AnalysisOptions::default(), &mut analysis, &AnalysisDataSources::default());
shaper.shape_text(
    text,
    &analysis,
    &vec![0; char_count], // A style index for each character.
    Selector,             // Your `FontSelector`, which chooses fonts and shaping options.
    false,                // Don't produce safe-to-concat flags.
    &mut shaped_text,
);

// You can create lines from any two character positions. Here we break inside "ffi", which the
// font may have shaped into a single ligature glyph, and hyphenate it as "suf-fixal".
let break_char = text.chars().position(|c| c == 'f').unwrap() as u32 + 1;
let hyphen = Some(Edit::new(0, "-"));

for (chars, end_edit) in [(0..break_char, hyphen), (break_char..char_count as u32, None)] {
    let (start, _) = reshaper.measure_start(text, &shaped_text, chars.start, None);
    let end = reshaper.measure_end(text, &shaped_text, chars.end, end_edit);
    let line = reshaper.line(text, &shaped_text, &start, &end);
    // How much reshaping changed the line's advance, which you could use to compare the line to
    // the available width.
    std::dbg!(line.advance_delta());

    let line = reshaper.push_line(text, &shaped_text, &line, &mut reshaped_text);

    // In logical order, the line consists of its reshaped start, unchanged source shaped
    // clusters, and its reshaped end.
    let kept = line.source_shaped_clusters_range();
    let kept_slices = (0..shaped_text.runs().len() as u32).filter_map(|run| {
        let slice = shaped_text.run_slice(run);
        let run = slice.shaped_clusters_range();
        let clusters = run.start.max(kept.start)..run.end.min(kept.end);
        (!clusters.is_empty()).then(|| slice.narrow(clusters))
    });
    let [start, end] = [line.start_run(), line.end_run()]
        .map(|run| run.map(|run| reshaped_text.run_slice(&shaped_text, run)));

    for slice in start.into_iter().chain(kept_slices).chain(end) {
        // You can, for example, measure grapheme advances for hit-testing or placing carets.
        for grapheme in slice.graphemes_start() {
            std::dbg!(grapheme);
        }

        // Or get glyphs for rendering. This walks in logical order; for rendering you'd reorder
        // runs and clusters according to their bidi level.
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
