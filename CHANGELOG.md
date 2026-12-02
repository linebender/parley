<!-- Instructions

This changelog follows the patterns described here: <https://keepachangelog.com/en/>.

Subheadings to categorize changes are `added, changed, deprecated, removed, fixed, security`.

This changelog is updated based on pull request bodies - see `.github/pull_request_template.md`.
In general, when submitting a PR, you should generally not manually edit this file.
Every change to this file must be written by a human.

-->

# Changelog

## [Unreleased]

This release has an [MSRV] of 1.96.

## [0.14.0] - 2026-12-02

This release has an [MSRV] of 1.96.

### Highlights

Parley now reshapes lines after line breaking, so that the correct glyphs and kerning are used at each line's edges.
Lines are now also allowed to break inside ligatures.
For example, when a line breaks inside a ligature like "fi", which is common in Latin fonts, the resulting lines get separate "f" and "i" glyphs.
In cursive scripts such as Arabic, letters keep their contextual joining forms across breaks.

Parley Engine now supports reshaping with insertions and substitutions at line edges.
This is useful for hyphenation, including where hyphenating changes a word's spelling: for example, the Dutch word "skiën" can become "ski-en" across a break.
Parley does not hyphenate yet.

### Added

#### Parley

- Line breaking now reshapes the lines, such that the correct glyphs and kerning are applied across breaks. ([#930][] by [@tomcur][])
- `BreakLines::break_next_with_length` can now break at any character boundary. Breaking inside a ligature, for example, will reshape the resulting lines. ([#993][] by [@tomcur][])
- Added `push_shaping_split` on the layout builders, to allow breaking ligatures at an arbitrary location within the text. ([#973][] by [@DJMcNab][])
- `StyleRunBuilder::push_modified_style` helper method to derive a style from an existing style ([#976][] by [@nicoburns][])
- For bidirectional text, we now apply [UAX #9 L1 bidi reordering](https://www.unicode.org/reports/tr9/#L1) after line breaking. ([#1000][] by [@tomcur][])

#### Parley Engine

- Added support for reshaping of lines, including insertions and substitutions at line edges. ([#908][] by [@tomcur][], [#988][] by [@tomcur][])  
  `Reshaper` reshapes glyphs at a line's start and end, e.g., when a line break falls within a ligature or cursive word. An `Edit` can be applied at a line's edges, such as inserting a hyphen or replacing characters (e.g., the Dutch "skiën" when broken across a line can be spelled as "ski-en").  `Reshaper::{measure_start, measure_end}` measure how breaking at a position would change the line's advance. Use `Reshaper::{line, push_line}` to form the line and commit it to a `ReshapedText`.
- Added a `ShapedCluster::has_internal_soft_wrap_opportunity` flag. ([#995][] by [@tomcur][])
- Added `CharInfo::is_bidi_reset_at_line_end`, indicating whether according to [UAX #9 L1](https://www.unicode.org/reports/tr9/#L1) the character's bidi level should be reset to the paragraph's when it's part of whitespace that ends the line. ([#1000][] by [@tomcur][])

#### Fontique

- Breaking change: Added `FontInfoOverride::unicode_range`, which can be used to limit font matching to specific ranges, like CSS Fonts 4's `unicode-range`. ([#956][] by [@tomcur][])  
  Use `UnicodeRangeSet` to define such a set.
- Fontique now has best-effort support for using the system fontconfig for font enumeration on NetBSD, DragonflyBSD, and OpenBSD. ([#977][] by [@nicoburns][])  
  As is already the case on Linux/FreeBSD, this can cause applications built with Fontique to fail to load on those systems if `fontconfig` is not present. This can be mitigated by enabling the `fontconfig-dlopen` feature to do runtime detection of `fontconfig`.

#### Parlance

- Added the `Synthesis` type, moved from Fontique. ([#958][] by [@nicoburns][])

### Changed

#### Parley

- Breaking change: `InlineBoxKind` was dropped. `InlineBoxKind::CustomOutOfFlow` has been replaced by a separate `FloatedBox`. In CSS parlance, an `InlineBox` is now always an "atomic inline". ([#940][] by [@tomcur][])  
  The old `InlineBoxKind::OutOfFlow` functionality has been replaced by `Layout::primary_caret`: those out-of-flow boxes used to simply mark an anchor in the text without impacting layout. `Layout::primary_caret` returns that position.

  `Layout::inline_boxes` now only yields `InlineBox`; use `Layout::floated_boxes` for `FloatedBox`.

  Floated boxes are no longer part of line output. E.g., `Line::items()` doesn't yield them and `Run::index` is now contiguous. `BreakerState::append_inline_box_to_line` has been removed. Previously, that call allowed adding height to a line when an `InlineBoxKind::CustomOutOfFlow` was reached, though that wasn't intended usage. If you depended on that behavior, consider using a zero-width `InlineBox` instead.
- Breaking change: `StyleRunBuilder::push_style` now takes a `parent: Option<u16>` parameter ([#976][] by [@nicoburns][])
- Breaking change: `LayoutContext::style_run_builder` no longer has a `text` parameter. This parameter is now passed to `StyleRunBuilder::build` / `StyleRunBuilder::build_into` instead. ([#976][] by [@nicoburns][])
- Breaking change: Upgraded to icu4x 2.4.x ([#986][] by [@nicoburns][])
- Upgraded to read-fonts 0.47, skrifa 0.50, harfrust 0.16 ([#985][] by [@nicoburns][])
- Lines can now break at all soft wrap opportunities, including inside shaped clusters such as ligatures. ([#992][], [#996][] by [@tomcur][])  
  Emergency breaks inside shaped clusters before graphemes are also taken, as well as soft wrap opportunities inside graphemes. Lines on either side of breaks inside ligatures get reshaped.
- Letter-spacing no longer applies inside runs of cursive scripts. ([#1001][] by [@DJMcNab][])

#### Parley Engine

- `CharCluster::calculate_coverage` now accepts `FnMut` instead of `Fn`. ([#961][] by [@tomcur][])
- Breaking change: `ShapedRun`'s and `TextRange`'s range fields are now `core::range::Range` instead of `core::ops::Range`. ([#963][] by [@tomcur][])
- `ShapedRun` and `TextRange` are now `Copy`. ([#963][] by [@tomcur][])

#### Fontique

- Breaking change: `Synthesis::variation_settings` now returns an iterator of `(parlance::Tag, f32)` instead of a `&[(read_fonts::types::Tag, f32)]` slice. ([#886][] by [@nicoburns][])

### Removed

#### Parley

- Breaking change: `Run::cluster_range` was removed. There is no direct replacement; let us know if you depended on this API. ([#982][] by [@tomcur][])

### Fixed

#### Fontique

- `Collection::fallback_families` no longer returns stale results after a call to `Collection::clear`. ([#997][] by [@tomcur][])

## [0.13.0] - 2026-11-06

This release has an [MSRV] of 1.88.

### Added

#### Parley

- `set_dictionary_provider` on layout builders, to allow using non-embedded dictionaries for segmentation. ([#881][] by [@DJMcNab][])
- `Layout::span_metrics` and `GlyphRun::span_metrics`, exposing the first-available-font metrics of any span, not only the root. ([#920][] by [@conor-93][])
- `Layout::primary_caret` returns the line containing `byte_index` and the x-coordinate of the primary caret there. ([#939][] by [@tomcur][])  
  The primary caret is where text in the paragraph's direction would be inserted. Where the text direction changes, this would be the position of a bidi neutral.
- A new `CollapsedSpace` style. Allows whitespace to be collapsed to an ideographic space which is useful for implementing `text-transform: full-width`. ([#887][] by [@nicoburns][])

#### Parley Engine

- Breaking change: Added `AnalysisOptions::inline_objects`. ([#902][] by [@tomcur][])  
  Inline objects (like images) can now be carried in the text as a U+FFFC OBJECT REPLACEMENT CHARACTER and listed in the analysis options. The soft wrap opportunities of each object can be specified separately. Each such object becomes a `ShapedCluster` of its own; those clusters' advances can be set using `ShapedText::set_inline_object_advance`.
- Breaking change: `AnalysisDataSources`, which allows providing non-embedded data for segmentation. This now must be provided in `Analyzer::analyze`. ([#881][] by [@DJMcNab][])
- Breaking change: `Shaper::shape_text` now takes a `produce_safe_to_concat_flags` argument. ([#876][] by [@tomcur][])  
  When `true`, `ShapedCluster::is_safe_to_concat_before` reports whether the text can be changed on one side of the shaped cluster's start.
- Breaking change: Added `ShapeOptions::point_size`, which is the logical font size, ignoring any scale factor. ([#942][] by [@nicoburns][])  
  It is used for size-dependent shaping, such as tracking from the AAT `trak` table. `ShapeOptions::font_size` remains the scaled font size.
- `ShapedRun` now stores the font features and the run's script and language the run was shaped with in `ShapedRun::{features_range, script, language}` and `ShapedText::features`. ([#879][] by [@tomcur][])

### Changed

#### Parley

- Breaking change: `Layout::align` has been removed in favour of `Layout::set_alignment`. ([#941][] by [@DJMcNab][])  
  You must now instead use `Layout::set_alignment` before line breaking:

  ```diff
     let mut layout = builder.build(...);
  +  layout.set_alignment(Alignment::Center, AlignmentOptions::default());
     layout.break_all_lines(Some(max_width));
  -  layout.align(Alignment::Center, AlignmentOptions::default());
  ```

  `Start` alignment is now the default (it was previously implicitly `Left`), so an `align(Alignment::Start, AlignmentOptions::default)` call can be removed instead.
- Breaking change: In-flow inline boxes are now represented in the text by a U+FFFC OBJECT REPLACEMENT CHARACTER. ([#902][] by [@tomcur][])  
  Using the `TreeBuilder`, these characters are added automatically. Using `StyleRunBuilder` or `RangedBuilder`, the caller must add them. Each such box becomes its own `layout::Cluster`, so code that walks clusters will see the inline boxes.
- Breaking change: `Layout::inline_boxes_mut` was replaced by `Layout::edit_inline_box`. ([#902][] by [@tomcur][])
- Upgrade to `read-fonts` 0.46, `skrifa` 0.49, `harfrust` 0.15. ([#898][] by [@nicoburns][])

#### Parley Engine

- Breaking change: `ShapedRun` is now marked `#[non_exhaustive]`. ([#879][] by [@tomcur][])
- Breaking change: `CharCluster::calculate_coverage` no longer takes an `AnalysisDataSources` parameter. ([#911][] by [@tomcur][])
- Graphemes can now span across `ShapedSlice` edges. ([#927][] by [@tomcur][])  
  This is useful if, e.g., a line break falls inside some exotic graphemes (like between a space and a combining mark). See `{Atom, ShapedSlice}::{grapheme_continues_before, grapheme_continues_after}` and `Grapheme::{continues_before, continues_after}`.

#### Fontique

- `fontique` no longer uses Fontconfig when targeting OpenHarmony (`target_env = "ohos"`); the dummy system backend is used instead. ([#913][] by [@springmin][])

### Removed

#### Parley Engine

- Breaking change: `ShapedRun::advance` has been removed. ([#916][] by [@tomcur][])  
  You can sum `text.run_slice(i).shaped_clusters().iter().map(|c| c.advance)` instead.
- Breaking change: `CharacterFlags::new` is no longer public. ([#915][] by [@tomcur][])

### Fixed

#### Parley

- Parley now correctly handles fonts with descent metrics encoded as a positive value. ([#877][] by [@nicoburns][])
- `Cluster::visual_offset` now includes the offset caused by shifting through `BreakerState::set_line_x`. ([#933][] by [@tomcur][])  
  This also corrects the geometry used and returned by `Cursor`.
- Letter spacing no longer applies to some zero-width formatting characters. ([#924][] by [@DJMcNab][])
- In-flow inline boxes in bidirectional text are now ordered as neutral characters, following CSS Writing Modes 4 § 2.4.3. ([#902][] by [@tomcur][])
- The caret can now be placed on both sides of an in-flow inline box, and selection now spans a box exactly when it covers the box's character. ([#902][] by [@tomcur][])
- Contextual shaping now correctly handles the presence of in-flow inline boxes: e.g., Arabic letters no longer join across a box. ([#902][] by [@tomcur][])
- In-flow inline boxes added through `RangedBuilder` or `StyleRunBuilder` are now vertically aligned against the style span they are in. Previously, they were always aligned against the root style. ([#902][] by [@tomcur][])
- Empty text is no longer laid out as a space, fixing, e.g., caret positions on empty text. ([#944][] by [@tomcur][])  
  Note that empty text still gets a line, but it no longer has any runs, so `Line::runs` is empty for it.
- Tracking from the AAT `trak` table is now looked up using the logical font size. Previously, it used the scaled font size, giving incorrect tracking when the layout's scale was not 1. ([#942][] by [@nicoburns][])

#### Parley Engine

- `ShapedCluster::is_safe_to_break_before` and `Atom::is_safe_to_break_before` now return whether the text can be broken logically before this shaped cluster without reshaping; previously they always returned `false`. ([#876][] by [@tomcur][])

#### Fontique

- Italic and oblique styles using a variable font's `slnt` axis now slant clockwise. Previously, the synthesized `slnt` value had the wrong sign, which would usually leave glyphs upright. ([#922][] by [@tomcur][])
- Select the correct variable font width and style in synthesis when the axis defaults and declared attributes conflict. ([#921][] by [@tomcur][])
- `FontInfo::style` now reports oblique angles with the correct sign. ([#923][] by [@tomcur][])

## [0.12.0] - 2026-10-09

This release has an [MSRV] of 1.88.

### Highlights

#### Parley Engine

This release introduces `parley_engine`, a lower-level crate for applications that need more control over text layout than Parley's web-style model allows, such as typesetters implementing their own line-breaking algorithms.
Parley itself is now built on top of it.
Parley Engine analyzes paragraphs of text, resolving details like line break opportunities, grapheme boundaries, bidirectional text embedding levels, and emoji presentation, and shapes them with caller-provided font selection.
Layout decisions, such as where to break lines and how to align or stack them, are left to the caller.
Work is underway to support reshaping of lines, e.g., when a break falls within a ligature or splits a word in a cursive script.

#### Whitespace handling

Parley now implements whitespace hanging rules following [CSS Text 4][css-text-4], and `parley::TreeBuilder` can now collapse whitespace according to CSS's `white-space-collapse` property; see [`style::WhiteSpaceCollapse`][style-white-space-collapse-012].

[css-text-4]: https://www.w3.org/TR/css-text-4/
[style-white-space-collapse-012]: https://docs.rs/parley/0.12.0/parley/style/enum.WhiteSpaceCollapse.html

#### Vertical alignment

Lines in a layout are now sized more closely to [the CSS line box model][css-line-box].
Inline boxes and spans of text can be vertically aligned following the keywords and lengths of [CSS 2.2's `vertical-align`][css-2-vertical-align]; see [`style::VerticalAlign`][style-vertical-align-012].

[css-line-box]: https://www.w3.org/TR/CSS22/visuren.html#line-box
[css-2-vertical-align]: https://www.w3.org/TR/CSS22/visudet.html#propdef-vertical-align
[style-vertical-align-012]: https://docs.rs/parley/0.12.0/parley/style/struct.VerticalAlign.html

#### Grapheme clusters

`parley::layout::Cluster` now spans whole [extended grapheme clusters][unicode-extended-grapheme-cluster], instead of single characters.
Carets and selections no longer land inside graphemes (such as between a letter and its combining accent); within a ligature, carets land between its graphemes at evenly spaced positions.

[unicode-extended-grapheme-cluster]: https://www.unicode.org/reports/tr29/#Grapheme_Cluster_Boundaries

### Added

#### Parley

- Breaking change: The baselines of inline boxes can now be specified. ([#639][] by [@nicoburns][])
- Breaking change: The `VerticalAlign` style, allowing vertical alignment of inline spans to be specified. ([#766][] by [@nicoburns][])  
  `Layout::{inline_boxes, inline_boxes_mut}` now return `impl ExactSizeIterator` instead of slices.
- Breaking change: `AlignmentOptions::last_line_alignment`, which allows the alignment of the last line to be configured. ([#872][] by [@nicoburns][])  
  This is especially useful in combination with justification.
- Breaking change: Added the `WhiteSpaceCollapse::{PreserveBreaks, BreakSpaces}` variants. ([#812][], [#833][] by [@nicoburns][])
- Breaking change: Support for the CSS `line-break` style. This controls line-breaking behaviour of CJK text. ([#843][] by [@nicoburns][])
- Breaking change: Added `LineMetrics::content_block_{min, max}_coord`, which are the typographic content bounds of a line independent of line height. ([#697][] by [@tomcur][])
- Breaking change: Added `LineMetrics::indent`, which is the text indent applied to the line. ([#893][] by [@tomcur][])
- `Layout::text_len` and `Layout::alignment`, `Cursor::upstream_cluster` and `Cursor::downstream_cluster`, `PlainEditor::is_cursor_visible`, and `PlainEditorDriver::set_selection`. ([#716][] by [@DataTriny][] and [@nicoburns][])  
  `ClusterPath::new` and the `Style::locale` field are now public as well.
  Together these make it possible to build an accessibility integration outside of Parley.
- `Layout::root_span_metrics`, to help with placing directly drawn bullet points. ([#867][] by [@DJMcNab][])
- `Cluster::style_index` and `GlyphRun::style_index`. ([#661][] by [@tomcur][])
- The base direction of paragraphs can now be set using `{RangedBuilder, StyleRunBuilder, TreeBuilder, PlainEditor}::set_base_direction`. ([#708][] by [@waywardmonkeys][], [#858][] by [@nicoburns][])
- `Layout::clear` to clear the contents of a layout. This can be used to clean up font resources. ([#804][] by [@taj-p][])
- `Cluster` and `Run` are now `Copy` and `Clone` for any brush. ([#715][] by [@tomcur][])
- `TreeBuilder::text()` and `TreeBuilder::has_pending_whitespace()`, which allow the current state of the `TreeBuilder`'s processed text to be inspected. ([#856][] by [@nicoburns][])

#### Parley Engine

- Initial release. See the highlights above. ([@tomcur][], with contributions from [@DJMcNab][], [@fundon][], [@GoCoder7][], [@nicoburns][], [@Soundcreates][], [@taj-p][] and [@waywardmonkeys][])

#### Fontique

- `Collection::family_ids` to iterate over unique font family identifiers. ([#725][] by [@tomcur][])

### Changed

#### Parley

- Breaking change: `Cluster` now spans a full grapheme cluster instead of a single character. ([#715][] by [@tomcur][])  
  Shaped clusters that cross grapheme boundaries are represented using the existing `Cluster::is_ligature_start` and `Cluster::is_ligature_continuation`; note these methods previously encoded graphemes as well.
  Shaped clusters' advances are split evenly over the grapheme clusters they overlap.
  `Run::cluster_range` now returns grapheme cluster indices relative to the run's shaped run.
- Breaking change: lines with mixed inline content, like different fonts or sizes, or inline boxes, are now sized more closely to the CSS line-box model. ([#697][] by [@tomcur][])  
  The `LineMetrics::{ascent,descent,leading}` fields were removed, and `LineMetrics::block_{min,max}_coord` now describe the block-axis layout bounds of each line box.
  Glyphs may overflow these layout bounds, especially when a small line height is used.
  `LineMetrics::content_block_{min,max}_coord` provide the typographic content bounds, covering typographic ascent and descent as well as inline boxes, ignoring the specified line height.
  Note glyphs overflow these content bounds as well, for example when many combining marks are stacked.
  The union of the line-box and content bounds is close to the old `LineMetrics::block_{min,max}_coord` fields.
- Breaking change: `layout::Cluster::first_style` was renamed to `layout::Cluster::style`. ([#660][] by [@tomcur][])
- Breaking change: `WhiteSpaceCollapse` is now a style, and `TreeBuilder::set_white_space_mode` was removed. ([#814][] by [@nicoburns][])
- Breaking change: `LineMetrics::trailing_whitespace` was renamed to `LineMetrics::hanging_advance`. Following CSS Text 4 § 4.3.2, non-breaking spaces no longer hang past line ends. ([#762][] by [@tomcur][])
- Breaking change: `LineBreakData::{advance, line_height}` were replaced by `LineBreakData::metrics`, which holds the line's full `LineMetrics`. ([#892][] by [@nicoburns][], [#893][] by [@tomcur][])
- Breaking change: `Run::normalized_coords` now returns `&[NormalizedCoord]` instead of `&[i16]`. ([#679][] by [@tomcur][])  
  Use `NormalizedCoord::to_bits`, or cast the slice using the new `bytemuck` feature.
- Ideographic spaces can now hang past line ends. ([#784][] by [@tomcur][])
- Following CSS Text 4 § 4.3.2, trailing `WhiteSpaceCollapse::Preserve` whitespace before a forced line break or at the end of the text now hangs only as far as it overflows the line. ([#790][] by [@tomcur][])
- Applying letter spacing now stops optional ligatures from forming. ([#731][] by [@tomcur][])
- OutOfFlow inline boxes no longer produce line-break opportunities ([#797][] by [@nicoburns][])
- When no fonts are returned by the font query, Parley now falls back to selecting any font from the collection. ([#722][] by [@tomcur][])

#### Fontique

- Synthetic font emboldening is now only requested if the weight difference is greater than 200. ([#724][] by [@taj-p][])
- The `&QueryFont` passed by `Query::matches_with` now lives as long as the query borrow itself. ([#841][] by [@tomcur][])

### Removed

#### Parley

- Breaking change: the `accesskit` feature, and the AccessKit integration it enabled, were removed. ([#716][] by [@DataTriny][] and [@nicoburns][])  
  The integration now lives in the `editor` example, where it is easier to evolve and can be copied and adapted by consumers.
  This removed `LayoutAccessibility`, `PlainEditor::try_accessibility`, `PlainEditorDriver::accessibility`, `PlainEditorDriver::select_from_accesskit`, `Cursor::from_access_position`, `Cursor::to_access_position`, `Selection::from_access_selection`, and `Selection::to_access_selection`.
- Breaking change: `ClusterPath::logical_index` was removed. You can resolve the path to a `Cluster` using `ClusterPath::cluster`. `ClusterPath` still provides the line and run indices, but should otherwise be treated as an opaque handle. ([#810][] by [@tomcur][])
- Breaking change: `layout::Run::{logical_to_visual, visual_to_logical}` were removed. Use `layout::Run::visual_clusters` or `layout::Cluster::{next, previous}_visual` instead. ([#810][] by [@tomcur][])
- Breaking change: the `Glyph::style_index` field was removed. Use `Cluster::{style, style_index}` or `GlyphRun::{style, style_index}` instead. ([#661][] by [@tomcur][])
- Breaking change: `layout::Run::metrics()` was removed, use `layout::Run::font_metrics()` instead. ([#679][] by [@tomcur][])

### Fixed

#### Parley

- Shaping across style boundaries now uses the surrounding context to select the correct glyphs. ([#740][] by [@tomcur][])
- Cursor movement and hit-testing no longer place the caret inside grapheme clusters. ([#715][] by [@tomcur][])
- `editing::Cursor::{previous,next}_logical_word` now land at the previous/next logical start of a word and skip over whitespace. ([#215][] by [@tomcur][])
- Letter and word spacing is now applied once per grapheme. Previously, spacing was mistakenly counted for each character in the grapheme. ([#738][] by [@tomcur][])
- `Layout::width` no longer under-reports widths when there are explicit newlines present and the style has non-zero letter spacing. Previously, an explicit newline would erroneously subtract the configured letter spacing from its line. ([#738][] by [@tomcur][])
- Shaping now honours script and region subtags for correct handling of, for example, zh-Hans and zh-Hant. ([#756][] by [@taj-p][] and [@DJMcNab][])
- All line height changes within a run now contribute to the line box. ([#863][], [#864][] by [@tomcur][])
- Fix `calculate_content_widths` when an inline box immediately follows a hard/explicit newline. It was previously incorrectly counted as being before the newline. ([#746][] by [@nicoburns][], [#772][] by [@tomcur][])
- In `calculate_content_widths`, the max-content width is now floored by the min-content width. ([#834][] by [@nicoburns][])  
  This follows CSS in guarding against cases where the max-content width could be smaller than the min-content width, e.g., in the presence of inline boxes with negative margins.
- `Layout::calculate_content_widths` now correctly handles hanging of consecutive trailing white space and trailing white space consisting of separate runs (e.g., due to font size changes). ([#785][] by [@tomcur][])
- `Layout::calculate_content_widths` now accounts for text indent. ([#866][] by [@nicoburns][], [#889][] by [@tomcur][])
- Justification of lines with overflowing trailing spaces now correctly distributes free space over all interior spaces. ([#738][] by [@tomcur][])
- Lines aligned with justification now correctly handle runs of consecutive trailing spaces. ([#760][] by [@tomcur][])
- Trailing white space consisting of separate runs (e.g., due to font size changes) now hangs past line ends. ([#762][] by [@tomcur][])
- Collapsible white space is now collapsed across style span and inline box boundaries instead of being trimmed at each span boundary, and is removed around hard line breaks. ([#786][] by [@nicoburns][] and [@tomcur][])
- Non-breaking spaces are now preserved when collapsing whitespace. ([#734][] by [@subotac][])
- Mandatory line breaks (`\n`, `\r\n`, U+2028, U+2029) directly following Thai, Khmer or Lao text are no longer dropped. ([#781][] by [@nicoburns][])
- Text that shapes into zero glyphs is no longer silently dropped. ([#805][] by [@tomcur][])  
  This fixes some esoteric interactions, such as the string `\r\u{00AD}\n` losing the mandatory newline if the `\u{00AD}` soft-hyphen was shaped with a font missing a space glyph.
- When using the `TreeBuilder`, out-of-flow boxes are now correctly positioned within the text. ([#815][] by [@tomcur][])
- Parley's detection of Emoji is now more robust. ([#811][] by [@fundon][] and [@DJMcNab][])
- Fixed CJK and Korean word boundary navigation in `Cluster::is_word_boundary()`, properly distinguishing UAX #29 word boundaries from UAX #14 line break opportunities. ([#819][] by [@GoCoder7][], [#829][] by [@tomcur][])  
  Word boundaries of complex scripts, in the absence of dictionary data, now follow Unicode rules.
- Apply `TextWrapMode::NoWrap` to line-breaking opportunities following inline boxes ([#844][] by [@nicoburns][])
- `PlainEditor::set_text` no longer crashes on the next edit when the old cursor is outside the new text; the cursor is clamped to the new text. ([#850][] by [@teolines][])
- In case a font does not carry decoration metrics like underline size, the fallbacks now scale with the font size instead of staying in font units, and the fallback underline is now placed below the baseline instead of above. ([#878][] by [@tomcur][])
- Fix reporting of soft wrap opportunities around forced breaks. ([#676][] by [@DJMcNab][], [#838][] by [@tomcur][])
- `\r\n` now gives a single forced break instead of two. ([#667][] by [@mvanhorn][], [#824][] by [@tomcur][])
- The root style is now consistently passed through when the text is empty. ([#721][] by [@tomcur][])
- State tracking of `YieldData::MaxHeightExceeded` has been corrected. ([#853][] by [@nicoburns][])
- Fix infinite loop in `break_remaining` with `CustomOutOfFlow` inline boxes. ([#753][] by [@nicoburns][])

#### Fontique

- Fix compilation on 32-bit platforms without 64-bit atomics (e.g. `mipsel-unknown-linux-gnu`). ([#672][] by [@nicoburns][])
- Don't panic when fontconfig exposes no fonts. ([#717][] by [@ogoffart][])
- `Collection::load_fonts_from_paths` no longer registers duplicate faces. ([#754][] by [@ChrisJr404][])
- All coverage variants for a family are now included in the query. ([#663][] by [@kane50613][])
- Select the correct variable font weight in synthesis when the default and declared weights conflict. ([#723][] by [@taj-p][])

## [0.11.1] - 2026-08-16

This release has an [MSRV] of 1.88.

### Changed

#### Parley

- Upgrade to `read-fonts` 0.41, `skrifa` 0.44, `harfrust` 0.12 ([#719][] by [@nicoburns][])

## [0.11.0] - 2026-06-24

This release has an [MSRV] of 1.88.

### Added

#### Parley

- Line break opportunity override ([#640][] by [@taj-p][]).
  The builders now have a `set_line_break_override` method which can be used to customise where Parley detects line-breaking opportunities. It can be called with `Some(parley::CHROMIUM_LINE_BREAK_OVERRIDE)` to make line-breaking match Chromium, or with a custom instance of `AsciiLineBreakTable` created with `AsciiLineBreakTableBuilder`. If you do not call the function then you will get the existing standard ICU-defined behavior.
- `From` conversions into `StyleProperty` for `FontWidth`, `FontStyle`, `FontWeight`, `WordBreak`, `OverflowWrap`, and `TextWrapMode`, matching the existing conversions for font family, variations, features, and line height. ([#643][] by [@waywardmonkeys][])

### Changed

#### Parley

- Upgrade to `read-fonts` 0.40, `skrifa` 0.43, `harfrust` 0.10 ([#650][] by [@nicoburns][])

### Fixed

#### Parley

- Fix font selection for emoji followed by a variation selector ([#637][] by [@kane50613][])

## [0.10.0] - 2026-06-01

This release has an [MSRV] of 1.88.

### Added

#### Parley

- Add `complex-scripts` Cargo feature to enable dictionary-based line and word breaking for complex scripts (CJK, Thai, Khmer, Lao, Myanmar). When disabled, the lightweight segmenter is used (no change in default behavior) ([#621][] by [@Linktime][])
- `PlainEditor`, `Layout`, `LayoutAccessibility`, and `Generation` now implement `Debug`. ([#615][] by [@NandishwarSingh][])
  Note: The `Layout` implementation provides a compact summary by default; the alternate form (`{:#?}`) formats the full underlying data.
- Add `StyleSet::clear` method ([#614][] by [@lainon1][])
- Restore the ability to use a different alignment width than breaking width ([#618][] by [@DJMcNab][])


#### Fontique

- Fontique supports FreeBSD ([#610][] by [@fundon][])

### Fixed

#### Parley

- `StyleRunBuilder` now handles a first style run that references a non-zero style table index. ([#626][] by [@waywardmonkeys][])
- Fix color emoji matching when emoji with non printing variation selector ([#617][] by [@fundon][])

### Changed

#### Parley

- Upgrade to harfrust 0.8 ([#632][] by [@nicoburns][])

## [0.9.0] - 2026-04-21

This release has an [MSRV] of 1.88.

### Added

#### Parley

- Floating boxes and other advanced layouts. ([#421][] by [@nicoburns][])

  This comes with a few changes to the API.
  Additionally, it brings a number of additional advanced capabilities to users who are calling the `break_lines()` function to use the  `BreakLines` struct directly:

  - The `Layout::align` method no longer accepts a `width` parameter.
    Text will now automatically be aligned relative to the `max_advance` passed to `break_all_lines()`, unless that is `Infinite` (or `f32::MAX` which we treat as infinite) in which case it will be aligned relative to the width of the longest line in the layout.
    Additionally, if a line is given a (non-infinite) line-specific `line_max_advance` using the advanced `BreakLines` API, then it will aligned relative to that width instead.
  - The `min_coord` and `max_coord` fields of `LineMetrics` which record the start and end position of the line in the block/y axis are renamed to `block_min_coord` and `inline_min_coord`, and there are new `inline_min_coord` and `inline_max_coord` which record the start and end position of the line in the x/inline axis.
  - Inline boxes now have an additional `InlineBoxKind` field.
    `InFlow` behaves like inline boxes in previous versions of Parley.
    `OutOfFlow` gets positioned like an `InFlow` box, but does not take up space (like `position:absolute` in CSS), and `CustomOutOfFlow` can be used in conjunction with the low-level `.break_lines()` API to implement floated boxes (like CSS `float`) which  position depends on the state of line breaking.
  - Each line can have it's x/y/width/height set individually, and text will lay out into that box (the width for each line must be less than or equal to the width of the overall layout).
    This enables text to be laid out around "excluded regions", by setting a line box that avoids those regions.
    The logic for computing the positions of each line is left to the user.

#### Fontique

- `FallbackKey` now implements `From<Script>` for convenience. ([#594][] by [@xStrom][])

### Changed

- Updated to `hashbrown` 0.17. ([#506][] by [@waywardmonkeys][])
- Updated to `read-fonts` 0.39, `skrifa` 0.42, and `harfrust` 0.6. ([#600][] by [@nicoburns][])

### Fixed

#### Parley

- Going to the start of text when moving up on a single line. ([#609][] by [@jordanhalase][])

#### Fontique

- CJK text on macOS when PingFangUI contains hvgl outlines. ([#598][] by [@dfrg][])

## [0.8.0] - 2026-03-27

This release has an [MSRV] of 1.88.

### Added

#### Parley

- CSS `text-indent` support. ([#551][] by [@devunt][])
- `break_line_with_next` method which implements a new line-breaking algorithm based on the number of characters rather than the width of the text. ([#575][] by [@taj-p][])
- `Layout::lines` now returns an iterator that also implements `ExactSizeIterator` and `DoubleEndedIterator`. ([#554][], [#560][] by [@xStrom])
- `BoundingBox` now implements `Debug`. ([#486][] by [@taj-p][])
- Lower-level `StyleRunBuilder` to go along with the existing `RangedBuilder` and `TreeBuilder`. `StyleRunBuilder` accept non-overlapping ranges of styles. ([#516][] by [@waywardmonkeys][])
- X-height, cap-height to RunMetrics. ([#523][] by [@elbaro][])
- All possible AccessKit text properties. ([#563][] by [@mwcampbell][])
- PlainEditor getters `scale`, `font_size`, and `default_style`. ([#571][] by [@zeophlite][])

#### Fontique

- `load_system_fonts` and `load_fonts_from_paths` methods. ([#540][] by [@nicoburns][])
- Method to convert non-shared `Collection`/`SourceCache` to shared variants. ([#541][] by [@nicoburns][])

### Fixed

#### Parley

- Max-content width being reset to 0 by mandatory line breaks. ([#531][] by [@nicoburns][])
- Cursor rectangle calculation for last line. ([#547][] by [@areopagitics][])
- Treat Line Separator and Paragraph Separator as mandatory break. ([#549][] by [@xorgy][])
- Justification space count for non-space line breaks. ([#565][] by [@devunt][])
- Font fallback by computing `map_len` in `fill_cluster_in_place`. ([#566][] by [@devunt][])

#### Fontique

- Clear fallback_families cache on attribute change. ([#562][] by [@dqii][])
- Fix font family name override being ignored during registration. ([#564][] by [@devunt][])
- Reset fallback cache when fallback families are modified. ([#567][] by [@devunt][])
- Panic on Windows 7. ([#589][] by [@guiguiprim][])

### Changed

#### Parley

- AccessKit has been updated to v0.24. ([#532][] by [@nicoburns][])
- Fontations has updated: harfrust (0.5), skrifa (0.40), read-fonts (0.37). ([#510][] by [@waywardmonkeys][])
- Parley now uses `icu4x` rather than `swash` for text analysis. ([#436][] by [@conor-93][] and [@taj-p][])

- `TextStyle` now uses separate lifetimes for family vs settings.
  This lets callers keep a long-lived font-family value while borrowing per-run settings without forcing both to share a single lifetime. ([#519][] by [@waywardmonkeys][])
- Breaking change: `Glyph::y` is now in Y-down coordinate space instead of Y-up coordinate space. ([#528][] by [@valadaptive][])

  **This does not change the API surface, but *will* change the behavior of existing code!** If you're iterating over non-positioned glyphs using the `GlyphRun::glyphs` method and positioning each glyph yourself, with code like:

  ```rust
  let run_y = glyph_run.baseline();
  for glyph in glyph_run.glyphs() {
    let glyph_y = run_y - glyph.y;
    ...
  }
  ```

  You'll need to update your code to *add* `glyph.y`, instead of subtracting it:

  ```rust
  let run_y = glyph_run.baseline();
  for glyph in glyph_run.glyphs() {
    let glyph_y = run_y + glyph.y;
    ...
  }
  ```

  If you instead use the `GlyphRun::positioned_glyphs` method, your code will not need to change.

#### Fontique

- The `windows` crate was updated to 0.62. ([#518][] by [@nicoburns][])
- On macOS: Enumerate system fonts via CoreText. ([#536][] by [@raiscui][], [#568][] by [@grebmeg][])

### Removed

#### Fontique

- Fontique no longer has conversions between it's script type and that of `icu4x` and `unicode_properties`.
  If you need these then you will now need to implement the conversions yourself (see linked PR for removed implementation). ([#512][] by [@waywardmonkeys][])

## [0.7.0] - 2025-11-24

This release has an [MSRV] of 1.83.

### Highlights

[#448][] by [@taj-p][]) and ([#449][] by [@nicoburns][] collectively fix a significant performance bug that occurred when laying
out large paragraphs of text.
Previously the time to perform layout was non-linear with respect to the input size and laying out
paragraphs of text with more than ~1k characters was very slow.

The new `TextWrapMode` style implements the semantics of the [`text-wrap-mode`](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/text-wrap-mode)
CSS property and allows text-wrapping to be disabled completely for a span of text.

### Migration

Some modules have been moved:

- `parley::editor` and `parley::layout::editor` are now `parley::editing`.
- `parley::layout::cursor` is now `parley::cursor`.

Fontique no longer sets the `dlopen` feature of `yeslogic-fontconfig-sys` by default. If you wish to run Fontique on a Linux system
without fontconfig installed then you will need to enable the new `fontconfig-dlopen` feature of the `fontique` crate.
If you wish to compile Fontique on a Linux system without the `fontconfig-dlopen` enabled then you will need the fontconfig dev
package (e.g. `libfontconfig1-dev` on Ubuntu) installed.

### Added

#### Parley

- Add `TextWrapMode` style. This allow line wrapping to be disabled completely for a span of text (excluding explicit line breaks). ([#367][] by [@nicoburns][])
- Add `Cluster::from_point_exact` method for hit-testing spans of text. This is useful for implementing "hover" or "click" functionality. ([#447][] by [@nicoburns][])

### Changed

#### Parley

- Split off various modules into "editing" folder. ([#440][] by [@PoignardAzur][])
- Split contents of layout/mod.rs file. ([#444][] by [@PoignardAzur][])

#### Fontique

- Make the yeslogic-fontconfig-sys/dlopen feature optional. [#467][] by [@ogoffart][])

### Fixed

#### Parley

- Running line height calculation. ([#448][] by [@taj-p][])
- Optimise line height computation. ([#449][] by [@nicoburns][])
- Add word and letter spacing to text layout based on style properties. ([#468][] by [@dolsup][])
- Hang trailing whitespace preceding explicit newline. ([#276][] by [@wfdewith][])

#### Fontique

- Fix build on platforms without 64bit atomics. ([#451][] by [@nicoburns][])

## [0.6.0] - 2025-10-06

This release has an [MSRV] of 1.82.

### Highlights

Parley now uses [HarfRust](https://github.com/harfbuzz/harfrust) rather than [Swash](https://github.com/dfrg/swash). This means that
Parley now has production-quality shaping for all scripts and can be recommended for general usage.

### Migration

As Parley now uses it's own `parley::BoundingBox` in place of `kurbo::Rect`, you may need to convert the type if you were
previously passing one of these values into a function that expects `kurbo::Rect`.
The following function may be used to perform this conversion:

```rust
fn bounding_box_to_rect(bb: parley::BoundingBox) -> kurbo::Rect {
    kurbo::Rect::new(bb.x0, bb.y0, bb.x1, bb.y1)
}
```

### Added

#### Parley

- Shift-click support through `Selection::shift_click_extension` and `PlainEditorDriver::shift_click_extension`. ([#385][] by [@kekelp][])
- Add some benchmarks using [Tango](https://github.com/bazhenov/tango). ([#405][] by [@taj-p][])

#### Fontique

- Cache character mapping metadata for each font to improve performance of font selection. ([#413][] by [@dfrg][])
- Upgrade `icu4x` dependencies to v2.x. ([#418][] by [@nicoburns][])
- Added an `unregister_font` method to remove a font from a collection. ([#395][] by [@taj-p][])

### Changed

#### Parley

- Breaking change: `Alignment` variants have been renamed to better match CSS. `Alignment::Justified` is now `Alignment::Justify` and `Alignment::Middle` is now `Alignment::Center`. ([#389][] by [@waywardmonkeys][])
- In the `PlainEditor`, triple-click now selects paragraphs rather than words ([#381][] by [@DJMcNab][])
- Updated to `accesskit` 0.21. ([#390][] by [@mwcampbell][])
- Uses `HarfRust` for text shaping. ([#400][] by [@taj-p][])
- Parley no longer depends on `peniko` or `kurbo`. ([#414][] by [@nicoburns][]):
  - Breaking change: The use of `peniko::Font` has been replaced with `linebender_resource_handle::FontData`, as such `parley::Font` is now called `Parley::FontData`.
    Note that this is the same type as in previous releases, and so is fully backwards-compatible, just with a different name.
  - Breaking change: The use of `kurbo::Rect` has been replaced with a new `parley::BoundingBox` type.

#### Fontique

- The fontconfig backend, used to enumerate system fonts on Linux, has been rewritten to call into the system's fontconfig library instead of parsing fontconfig's configuration files itself. This should significantly improve the behavior of system fonts and generic families on Linux. ([#378][] by [@valadaptive][])
- Fontique no longer depends on `peniko`. The use of `peniko::Blob` has been replaced with `linebender_resource_handle::Blob`. This is unlikely to affect users of the crate. ([#414][] by [@nicoburns][])

### Fixed

#### Parley

- Selection extension moves the focus to the side being extended. ([#385][] by [@kekelp][])
- Ranged builder default style not respecting `scale`. ([#368][] by [@xStrom][])
- Cluster source character not correct. ([#402][] by [@taj-p][])
- Don't justify the last line of a paragraph. ([#410][] by [@taj-p][])

#### Fontique

- Font family name aliases (secondary names for font families, often in another language) not being registered. ([#380][] by [@valadaptive][])

## [0.5.0] - 2025-06-01

This release has an [MSRV] of 1.82.

### Added

#### Parley

- Editor features required by Android IME. ([#334][] by [@mwcampbell][])

### Changed

#### Parley

- Breaking change: `Layout::min_content_width`, `Layout::max_content_width`, and `Layout::content_widths` have been replaced with `Layout::calculate_content_widths`, which does not internally cache the widths. This means that `Layout` is now `Sync` again, but callers will have to cache the min and max content widths themselves. ([#353][] by [@valadaptive][])
- Breaking change: the line height style property (`StyleProperty::LineHeight` and the `line_height` field on `TextStyle`) is now a `LineHeight` enum that allows you to specify absolute, font-size-relative, and font-metrics-relative line heights.
  Previously, it was always font-size-relative. ([#362][] by [@valadaptive][])
  - The default line height was previously `LineHeight::FontSizeRelative(1.0)` if you used `RangedStyleBuilder`, or `LineHeight::FontSizeRelative(1.2)` if you used `TreeStyleBuilder`.
    It is now `LineHeight::MetricsRelative(1.0)` in both cases.
    This will affect layout if you don't specify your own line height.
- Breaking change: `{RangedBuilder, TreeBuilder}::{build_into, build}` methods now consume `self`. ([#369][] by [@dhardy][])

## [0.4.0] - 2025-05-08

This release has an [MSRV] of 1.82.

### Migration

Quantization of vertical layout metrics is now optional.
For an easy upgrade we recommend enabling it by setting `quantize` to `true` when calling [`LayoutContext::ranged_builder`](https://docs.rs/parley/0.4.0/parley/struct.LayoutContext.html#method.ranged_builder) or [`LayoutContext::tree_builder`](https://docs.rs/parley/0.4.0/parley/struct.LayoutContext.html#method.tree_builder).

### Added

#### Parley

- Option to skip quantization of vertical layout metrics for advanced rendering use cases. ([#297][] by [@valadaptive][], [#344][] by [@xStrom][])
- The `WordBreak` and `OverflowWrap` style properties for controlling line wrapping. ([#315][] by [@valadaptive][])
- `PlainEditor` methods `raw_selection` and `raw_text`. ([#316][], [#317][] by [@mwcampbell][])
- `PlainEditor::selection_geometry_with`, the equivalent of `Selection::geometry_with` method. ([#318][] by [@valadaptive][])
- `BreakLines::is_done` method to check if all the text has been placed into lines. ([#319][] by [@valadaptive][])

### Changed

#### Parley

- Breaking change: `Selection::geometry`, `Selection::geometry_with`, and `PlainEditor::selection_geometry` now include the line indices that the selection rectangles belong to. ([#318][] by [@valadaptive][])
- Updated to `accesskit` 0.19. ([#294][] by [@waywardmonkeys][], [#348][] by [@xStrom][])
- Now displaying selected newlines as whitespace in the selection highlight. ([#296][] by [@valadaptive][])
- Made `BreakReason` public. ([#300][] by [@valadaptive][])

#### Fontique

- Breaking change: `Collection::register_fonts` now takes a `Blob<u8>` instead of a `Vec<u8>`. ([#306][] by [@valadaptive][])
- Breaking change: `Collection::register_fonts` now takes an optional second parameter which allows overriding the metadata used for matching the font. ([#312][] by [@valadaptive][])

### Fixed

#### Parley

- Text editing for layouts which contain inline boxes. ([#299][] by [@valadaptive][])
- Cursor navigation in RTL text sometimes getting stuck within a line. ([#331][] by [@valadaptive][])
- Using `Layout::align` on an aligned layout without breaking lines again. ([#342][] by [@xStrom][])
- Selection box height going below ascent + descent with small line heights. ([#344][] by [@xStrom][])
- Rounding error accumulation of vertical layout metrics. ([#344][] by [@xStrom][])

#### Fontique

- Panic on macOS when running in debug mode. ([#335][] by [@NoahR02][])

## [0.3.0] - 2025-02-27

This release has an [MSRV] of 1.82.

### Added

#### Parley

- `Generation` on `PlainEditor` to help implement lazy drawing. ([#143][] by [@xorgy][])
- Support for preedit for input methods in `PlainEditor`. ([#192][] by [@DJMcNab][], [#198][] by [@tomcur][])
- `PlainEditor` method to get a cursor area for use by the platform's input method. ([#224][] by [@tomcur][])
- `Layout` methods to calculate minimum and maximum content widths. ([#259][] by [@wfdewith][])
- `PlainEditor` now implements `Clone`. ([#133][] by [@nicoburns][])
- Navigation and byte selection operations for `PlainEditor`. ([#146][] by [@xorgy][])
- AccessKit integration. ([#166][] by [@mwcampbell][])
- `first_style` method to `Cluster`. ([#264][] by [@nicoburns][])

#### Fontique

- `FontStretch`, `FontStyle`, and `FontWeight` get helper functions `from_fontconfig`. ([#212][] by [@waywardmonkeys][])
- Impl `bytemuck` traits for `GenericFamily`. ([#213][] by [@waywardmonkeys][])

### Changed

#### Parley

- Breaking change: The cursor API has been completely reworked. ([#170][] by [@dfrg][])
- Breaking change: `PlainEditor`s API is now method-based rather than enum based. ([#154][] by [@mwcampbell][])
- Breaking change: `PlainEditor`'s semantics are no longer transactional. ([#192][] by [@DJMcNab][])
- Breaking change: `Alignment::Start` and `Alignment::End` now depend on text base direction.
  `Alignment::Left` and `Alignment::Right` are introduced for text direction-independent alignment. ([#250][] by [@tomcur][])
- Breaking change: `Layout` is no longer `Sync`. ([#259][] by [@wfdewith][])
- Breaking change: `PlainEditor`'s width is now `Option<f32>` rather than `f32`. ([#137][] by [@nicoburns][])
- Breaking change: Make alignment when free space is negative configurable. ([#241][] by [@nicoburns][])
- Allow Bidi `base_level` to be determined from text. ([#245][] by [@tomcur][])

#### Fontique

- Breaking change: `Stretch`, `Style`, and `Weight` renamed to `FontWidth`, `FontStyle`, `FontWeight`. ([#211][], [#223][] by [@waywardmonkeys][])
- Depend on `read-fonts` instead of `skrifa`. ([#162][] by [@nicoburns][])

### Fixed

#### Parley

- Alignment of right-to-left text. ([#250][], [#268][] by [@tomcur][])
- Performing line breaking or aligning a layout again, after justified alignment had been applied previously. ([#271][] by [@tomcur][])
- Placement of inline boxes. ([#163][] by [@spirali][])
- Cursor position for lines that are not left-aligned. ([#169][] by [@mwcampbell][])
- `Cursor::from_point` not using the line's offset. ([#176][] by [@DJMcNab][])
- Off-by-one error in `PlainEditor::cursor_at`. ([#187][] by [@tomcur][])
- Binary search in `Layout::line_for_offset`. ([#188][] by [@tomcur][])
- Whitespace collapsing at the start of inline spans. ([#191][] by [@nicoburns][])
- Collapsing selection. ([#201][] by [@tomcur][])
- Affinities not being ignored in `Selection::is_collapsed`. ([#202][] by [@tomcur][])
- Misc. inline box layout issues. ([#207][] by [@nicoburns][])
- Linebreaking for lines without text runs. ([#249][] by [@wfdewith][])
- Calculating trailing whitespace for all lines. ([#256][] by [@wfdewith][])
- Strip whitespace following a newline when whitespace collapsing is enabled. ([#254][] by [@nicoburns][])
- Account for inline boxes when collapsing whitespace after newlines. ([#280][] by [@nicoburns][])

#### Fontique

- Skip adding font family as fallback if it has zero coverage for given script. ([#182][] by [@richardhozak][])

## [0.2.0] - 2024-10-10

This release has an [MSRV] of 1.75.

### Added

#### Parley

- Example using `tiny-skia` which renders into a PNG. ([#55][] by [@nicoburns][])
    - Breaking change: There is now a blanket implementation for `Brush`.
- A Swash example which renders into a PNG. ([#54][] by [@nicoburns][])
- An example with Vello on Winit which shows a basic text editor .([#106][] by [@dfrg][])
- `PlainEditor`, a basic action-based text editor based on Parley `Selection` and `Cursor`. ([#126][] by [@xorgy][])
- Tree style builder. ([#76][] by [@nicoburns][])
- Conversions for `FontFamily`, `FontStack`, and `StyleProperty` to make styling more ergonomic. ([#129][] by [@xorgy][])

### Changed

#### General

- Repository layout updated to match Linebender standard. ([#59][] by [@waywardmonkeys][])

#### Parley

- Emoji clusters now get an Emoji family added by default. ([#56][] by [@dfrg][])
- Style builders now accept `Into<StyleProperty<'a, B: Brush>>` so you can push a `GenericFamily` or `FontStack` directly. ([#129][] by [@xorgy][])

#### Fontique

- Removed unsafe code from fontconfig cache. ([#78][] by [@waywardmonkeys][])
- Switched to `windows-rs` for `dwrite` backend. ([#85][] by [@dfrg][])

### Fixed

#### Fontique

- Search correct paths for fonts on Apple platforms. ([#71][] by [@waywardmonkeys][])

### Removed

#### Fontique

- Breaking change: removed conversion to/from `icu_properties::Script` for `fontique::Script`. ([#72][] by [@waywardmonkeys][])
    - This can be restored by using the `icu_properties` feature of `fontique`.

## [0.1.0] - 2024-05-01

This release has an [MSRV][] of 1.70.

- Initial release

[MSRV]: README.md#minimum-supported-rust-version-msrv

[@areopagitics]: https://github.com/areopagitics
[@ChrisJr404]: https://github.com/ChrisJr404
[@conor-93]: https://github.com/conor-93
[@DataTriny]: https://github.com/DataTriny
[@devunt]: https://github.com/devunt
[@dfrg]: https://github.com/dfrg
[@dhardy]: https://github.com/dhardy
[@DJMcNab]: https://github.com/DJMcNab
[@dolsup]: https://github.com/dolsup
[@dqii]: https://github.com/dqii
[@elbaro]: https://github.com/elbaro
[@fundon]: https://github.com/fundon
[@GoCoder7]: https://github.com/GoCoder7
[@guiguiprim]: https://github.com/guiguiprim
[@grebmeg]: https://github.com/grebmeg
[@jordanhalase]: https://github.com/jordanhalase
[@kane50613]: https://github.com/kane50613
[@kekelp]: https://github.com/kekelp
[@lainon1]: https://github.com/lainon1
[@Linktime]: https://github.com/Linktime
[@mvanhorn]: https://github.com/mvanhorn
[@mwcampbell]: https://github.com/mwcampbell
[@NandishwarSingh]: https://github.com/NandishwarSingh
[@nicoburns]: https://github.com/nicoburns
[@NoahR02]: https://github.com/NoahR02
[@ogoffart]: https://github.com/ogoffart
[@PoignardAzur]: https://github.com/@PoignardAzur
[@raiscui]: https://github.com/raiscui
[@richardhozak]: https://github.com/richardhozak
[@Soundcreates]: https://github.com/Soundcreates
[@spirali]: https://github.com/spirali
[@springmin]: https://github.com/springmin
[@subotac]: https://github.com/subotac
[@taj-p]: https://github.com/taj-p
[@teolines]: https://github.com/teolines
[@tomcur]: https://github.com/tomcur
[@valadaptive]: https://github.com/valadaptive
[@waywardmonkeys]: https://github.com/waywardmonkeys
[@wfdewith]: https://github.com/wfdewith
[@xorgy]: https://github.com/xorgy
[@xStrom]: https://github.com/xStrom
[@zeophlite]: https://github.com/zeophlite

[#54]: https://github.com/linebender/parley/pull/54
[#55]: https://github.com/linebender/parley/pull/55
[#56]: https://github.com/linebender/parley/pull/56
[#59]: https://github.com/linebender/parley/pull/59
[#71]: https://github.com/linebender/parley/pull/71
[#72]: https://github.com/linebender/parley/pull/72
[#76]: https://github.com/linebender/parley/pull/76
[#78]: https://github.com/linebender/parley/pull/78
[#85]: https://github.com/linebender/parley/pull/85
[#106]: https://github.com/linebender/parley/pull/106
[#126]: https://github.com/linebender/parley/pull/126
[#129]: https://github.com/linebender/parley/pull/129
[#133]: https://github.com/linebender/parley/pull/133
[#137]: https://github.com/linebender/parley/pull/137
[#143]: https://github.com/linebender/parley/pull/143
[#146]: https://github.com/linebender/parley/pull/146
[#154]: https://github.com/linebender/parley/pull/154
[#162]: https://github.com/linebender/parley/pull/162
[#163]: https://github.com/linebender/parley/pull/163
[#166]: https://github.com/linebender/parley/pull/166
[#169]: https://github.com/linebender/parley/pull/169
[#170]: https://github.com/linebender/parley/pull/170
[#176]: https://github.com/linebender/parley/pull/176
[#182]: https://github.com/linebender/parley/pull/182
[#187]: https://github.com/linebender/parley/pull/187
[#188]: https://github.com/linebender/parley/pull/188
[#191]: https://github.com/linebender/parley/pull/191
[#192]: https://github.com/linebender/parley/pull/192
[#198]: https://github.com/linebender/parley/pull/198
[#201]: https://github.com/linebender/parley/pull/201
[#202]: https://github.com/linebender/parley/pull/202
[#207]: https://github.com/linebender/parley/pull/207
[#211]: https://github.com/linebender/parley/pull/211
[#212]: https://github.com/linebender/parley/pull/212
[#213]: https://github.com/linebender/parley/pull/213
[#215]: https://github.com/linebender/parley/pull/215
[#223]: https://github.com/linebender/parley/pull/223
[#224]: https://github.com/linebender/parley/pull/224
[#241]: https://github.com/linebender/parley/pull/241
[#245]: https://github.com/linebender/parley/pull/245
[#249]: https://github.com/linebender/parley/pull/249
[#250]: https://github.com/linebender/parley/pull/250
[#254]: https://github.com/linebender/parley/pull/254
[#256]: https://github.com/linebender/parley/pull/256
[#259]: https://github.com/linebender/parley/pull/259
[#264]: https://github.com/linebender/parley/pull/264
[#268]: https://github.com/linebender/parley/pull/268
[#271]: https://github.com/linebender/parley/pull/271
[#276]: https://github.com/linebender/parley/pull/276
[#280]: https://github.com/linebender/parley/pull/280
[#294]: https://github.com/linebender/parley/pull/294
[#296]: https://github.com/linebender/parley/pull/296
[#297]: https://github.com/linebender/parley/pull/297
[#299]: https://github.com/linebender/parley/pull/299
[#300]: https://github.com/linebender/parley/pull/300
[#306]: https://github.com/linebender/parley/pull/306
[#312]: https://github.com/linebender/parley/pull/312
[#315]: https://github.com/linebender/parley/pull/315
[#316]: https://github.com/linebender/parley/pull/316
[#317]: https://github.com/linebender/parley/pull/317
[#318]: https://github.com/linebender/parley/pull/318
[#319]: https://github.com/linebender/parley/pull/319
[#331]: https://github.com/linebender/parley/pull/331
[#334]: https://github.com/linebender/parley/pull/334
[#335]: https://github.com/linebender/parley/pull/335
[#342]: https://github.com/linebender/parley/pull/342
[#344]: https://github.com/linebender/parley/pull/344
[#348]: https://github.com/linebender/parley/pull/348
[#353]: https://github.com/linebender/parley/pull/353
[#362]: https://github.com/linebender/parley/pull/362
[#367]: https://github.com/linebender/parley/pull/367
[#368]: https://github.com/linebender/parley/pull/368
[#369]: https://github.com/linebender/parley/pull/369
[#378]: https://github.com/linebender/parley/pull/378
[#380]: https://github.com/linebender/parley/pull/380
[#381]: https://github.com/linebender/parley/pull/381
[#385]: https://github.com/linebender/parley/pull/385
[#389]: https://github.com/linebender/parley/pull/389
[#390]: https://github.com/linebender/parley/pull/390
[#395]: https://github.com/linebender/parley/pull/395
[#400]: https://github.com/linebender/parley/pull/400
[#402]: https://github.com/linebender/parley/pull/402
[#405]: https://github.com/linebender/parley/pull/405
[#410]: https://github.com/linebender/parley/pull/410
[#413]: https://github.com/linebender/parley/pull/413
[#414]: https://github.com/linebender/parley/pull/414
[#418]: https://github.com/linebender/parley/pull/418
[#421]: https://github.com/linebender/parley/pull/421
[#436]: https://github.com/linebender/parley/pull/436
[#440]: https://github.com/linebender/parley/pull/440
[#444]: https://github.com/linebender/parley/pull/444
[#447]: https://github.com/linebender/parley/pull/447
[#448]: https://github.com/linebender/parley/pull/448
[#449]: https://github.com/linebender/parley/pull/449
[#451]: https://github.com/linebender/parley/pull/451
[#467]: https://github.com/linebender/parley/pull/467
[#468]: https://github.com/linebender/parley/pull/468
[#486]: https://github.com/linebender/parley/pull/486
[#506]: https://github.com/linebender/parley/pull/506
[#510]: https://github.com/linebender/parley/pull/510
[#512]: https://github.com/linebender/parley/pull/512
[#516]: https://github.com/linebender/parley/pull/516
[#518]: https://github.com/linebender/parley/pull/518
[#519]: https://github.com/linebender/parley/pull/519
[#523]: https://github.com/linebender/parley/pull/523
[#528]: https://github.com/linebender/parley/pull/528
[#531]: https://github.com/linebender/parley/pull/531
[#532]: https://github.com/linebender/parley/pull/532
[#536]: https://github.com/linebender/parley/pull/536
[#540]: https://github.com/linebender/parley/pull/540
[#541]: https://github.com/linebender/parley/pull/541
[#547]: https://github.com/linebender/parley/pull/547
[#549]: https://github.com/linebender/parley/pull/549
[#551]: https://github.com/linebender/parley/pull/551
[#554]: https://github.com/linebender/parley/pull/554
[#560]: https://github.com/linebender/parley/pull/560
[#562]: https://github.com/linebender/parley/pull/562
[#563]: https://github.com/linebender/parley/pull/563
[#564]: https://github.com/linebender/parley/pull/564
[#565]: https://github.com/linebender/parley/pull/565
[#566]: https://github.com/linebender/parley/pull/566
[#567]: https://github.com/linebender/parley/pull/567
[#568]: https://github.com/linebender/parley/pull/568
[#571]: https://github.com/linebender/parley/pull/571
[#575]: https://github.com/linebender/parley/pull/575
[#589]: https://github.com/linebender/parley/pull/589
[#594]: https://github.com/linebender/parley/pull/594
[#598]: https://github.com/linebender/parley/pull/598
[#600]: https://github.com/linebender/parley/pull/600
[#609]: https://github.com/linebender/parley/pull/609
[#610]: https://github.com/linebender/parley/pull/610
[#614]: https://github.com/linebender/parley/pull/614
[#615]: https://github.com/linebender/parley/pull/615
[#617]: https://github.com/linebender/parley/pull/617
[#618]: https://github.com/linebender/parley/pull/618
[#621]: https://github.com/linebender/parley/pull/621
[#626]: https://github.com/linebender/parley/pull/626
[#632]: https://github.com/linebender/parley/pull/632
[#637]: https://github.com/linebender/parley/pull/637
[#639]: https://github.com/linebender/parley/pull/639
[#640]: https://github.com/linebender/parley/pull/640
[#643]: https://github.com/linebender/parley/pull/643
[#650]: https://github.com/linebender/parley/pull/650
[#660]: https://github.com/linebender/parley/pull/660
[#661]: https://github.com/linebender/parley/pull/661
[#663]: https://github.com/linebender/parley/pull/663
[#667]: https://github.com/linebender/parley/pull/667
[#672]: https://github.com/linebender/parley/pull/672
[#676]: https://github.com/linebender/parley/pull/676
[#679]: https://github.com/linebender/parley/pull/679
[#697]: https://github.com/linebender/parley/pull/697
[#708]: https://github.com/linebender/parley/pull/708
[#715]: https://github.com/linebender/parley/pull/715
[#716]: https://github.com/linebender/parley/pull/716
[#717]: https://github.com/linebender/parley/pull/717
[#719]: https://github.com/linebender/parley/pull/719
[#721]: https://github.com/linebender/parley/pull/721
[#722]: https://github.com/linebender/parley/pull/722
[#723]: https://github.com/linebender/parley/pull/723
[#724]: https://github.com/linebender/parley/pull/724
[#725]: https://github.com/linebender/parley/pull/725
[#731]: https://github.com/linebender/parley/pull/731
[#734]: https://github.com/linebender/parley/pull/734
[#738]: https://github.com/linebender/parley/pull/738
[#740]: https://github.com/linebender/parley/pull/740
[#746]: https://github.com/linebender/parley/pull/746
[#753]: https://github.com/linebender/parley/pull/753
[#754]: https://github.com/linebender/parley/pull/754
[#756]: https://github.com/linebender/parley/pull/756
[#760]: https://github.com/linebender/parley/pull/760
[#762]: https://github.com/linebender/parley/pull/762
[#766]: https://github.com/linebender/parley/pull/766
[#772]: https://github.com/linebender/parley/pull/772
[#781]: https://github.com/linebender/parley/pull/781
[#784]: https://github.com/linebender/parley/pull/784
[#785]: https://github.com/linebender/parley/pull/785
[#786]: https://github.com/linebender/parley/pull/786
[#790]: https://github.com/linebender/parley/pull/790
[#797]: https://github.com/linebender/parley/pull/797
[#804]: https://github.com/linebender/parley/pull/804
[#805]: https://github.com/linebender/parley/pull/805
[#810]: https://github.com/linebender/parley/pull/810
[#811]: https://github.com/linebender/parley/pull/811
[#812]: https://github.com/linebender/parley/pull/812
[#814]: https://github.com/linebender/parley/pull/814
[#815]: https://github.com/linebender/parley/pull/815
[#819]: https://github.com/linebender/parley/pull/819
[#824]: https://github.com/linebender/parley/pull/824
[#829]: https://github.com/linebender/parley/pull/829
[#833]: https://github.com/linebender/parley/pull/833
[#834]: https://github.com/linebender/parley/pull/834
[#838]: https://github.com/linebender/parley/pull/838
[#841]: https://github.com/linebender/parley/pull/841
[#843]: https://github.com/linebender/parley/pull/843
[#844]: https://github.com/linebender/parley/pull/844
[#850]: https://github.com/linebender/parley/pull/850
[#853]: https://github.com/linebender/parley/pull/853
[#856]: https://github.com/linebender/parley/pull/856
[#858]: https://github.com/linebender/parley/pull/858
[#863]: https://github.com/linebender/parley/pull/863
[#864]: https://github.com/linebender/parley/pull/864
[#866]: https://github.com/linebender/parley/pull/866
[#867]: https://github.com/linebender/parley/pull/867
[#872]: https://github.com/linebender/parley/pull/872
[#876]: https://github.com/linebender/parley/pull/876
[#877]: https://github.com/linebender/parley/pull/877
[#878]: https://github.com/linebender/parley/pull/878
[#879]: https://github.com/linebender/parley/pull/879
[#881]: https://github.com/linebender/parley/pull/881
[#887]: https://github.com/linebender/parley/pull/887
[#889]: https://github.com/linebender/parley/pull/889
[#892]: https://github.com/linebender/parley/pull/892
[#893]: https://github.com/linebender/parley/pull/893
[#898]: https://github.com/linebender/parley/pull/898
[#902]: https://github.com/linebender/parley/pull/902
[#908]: https://github.com/linebender/parley/pull/908
[#911]: https://github.com/linebender/parley/pull/911
[#913]: https://github.com/linebender/parley/pull/913
[#915]: https://github.com/linebender/parley/pull/915
[#916]: https://github.com/linebender/parley/pull/916
[#920]: https://github.com/linebender/parley/pull/920
[#921]: https://github.com/linebender/parley/pull/921
[#922]: https://github.com/linebender/parley/pull/922
[#923]: https://github.com/linebender/parley/pull/923
[#924]: https://github.com/linebender/parley/pull/924
[#927]: https://github.com/linebender/parley/pull/927
[#930]: https://github.com/linebender/parley/pull/930
[#933]: https://github.com/linebender/parley/pull/933
[#939]: https://github.com/linebender/parley/pull/939
[#940]: https://github.com/linebender/parley/pull/940
[#941]: https://github.com/linebender/parley/pull/941
[#942]: https://github.com/linebender/parley/pull/942
[#944]: https://github.com/linebender/parley/pull/944
[#956]: https://github.com/linebender/parley/pull/956
[#958]: https://github.com/linebender/parley/pull/958
[#961]: https://github.com/linebender/parley/pull/961
[#963]: https://github.com/linebender/parley/pull/963
[#973]: https://github.com/linebender/parley/pull/973
[#976]: https://github.com/linebender/parley/pull/976
[#977]: https://github.com/linebender/parley/pull/977
[#982]: https://github.com/linebender/parley/pull/982
[#985]: https://github.com/linebender/parley/pull/985
[#986]: https://github.com/linebender/parley/pull/986
[#988]: https://github.com/linebender/parley/pull/988
[#992]: https://github.com/linebender/parley/pull/992
[#993]: https://github.com/linebender/parley/pull/993
[#995]: https://github.com/linebender/parley/pull/995
[#996]: https://github.com/linebender/parley/pull/996
[#997]: https://github.com/linebender/parley/pull/997
[#1000]: https://github.com/linebender/parley/pull/1000
[#1001]: https://github.com/linebender/parley/pull/1001

[Unreleased]: https://github.com/linebender/parley/compare/v0.14.0...HEAD
[0.14.0]: https://github.com/linebender/parley/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/linebender/parley/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/linebender/parley/compare/v0.11.1...v0.12.0
[0.11.1]: https://github.com/linebender/parley/compare/v0.10.0...v0.11.1
[0.11.0]: https://github.com/linebender/parley/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/linebender/parley/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/linebender/parley/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/linebender/parley/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/linebender/parley/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/linebender/parley/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/linebender/parley/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/linebender/parley/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/linebender/parley/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/linebender/parley/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/linebender/parley/compare/v0.0.0...v0.1.0
