// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests for `text-spacing-trim` using the Noto Sans CJK SC subset (with `halt`).

use parley::setting::Tag;
use parley::{
    FontFamily, FontFeature, FontFeatures, StyleProperty, TextSpacingTrim, TextSpacingTrimAdjacent,
    TextSpacingTrimEnd, TextSpacingTrimStart,
};

use crate::test_name;
use crate::util::TestEnv;

const TRIM_ADJACENT: TextSpacingTrim = TextSpacingTrim::new(
    TextSpacingTrimStart::Space,
    TextSpacingTrimAdjacent::Trim,
    TextSpacingTrimEnd::Space,
);

#[test]
fn text_spacing_trim_modes() {
    let mut env = TestEnv::new(test_name!(), None);
    let text = "水「（水）」水";
    // Compare the final 水: trim-adjacent trims the inner brackets; trim-all trims both pairs.
    for (trim, name) in [
        (TextSpacingTrim::SPACE_ALL, "space_all"),
        (TRIM_ADJACENT, "trim_adjacent"),
        (TextSpacingTrim::TRIM_ALL, "trim_all"),
    ] {
        let mut builder = env.ranged_builder(text);
        builder.push_default(FontFamily::Source("'Noto Sans CJK SC', Roboto".into()));
        builder.push_default(trim);
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        env.with_name(name).check_layout_snapshot(&layout);
    }
}

#[test]
fn text_spacing_trim_language_conventions() {
    let mut env = TestEnv::new(test_name!(), None);
    let text = "水。」。水：」：水";
    // Japanese (dot closes), Simplified Chinese (both close), Traditional Chinese (neither closes).
    for (language, name) in [("ja", "ja"), ("zh-Hans", "zh_hans"), ("zh-Hant", "zh_hant")] {
        let mut builder = env.ranged_builder(text);
        builder.push_default(FontFamily::Source("'Noto Sans CJK SC', Roboto".into()));
        builder.push_default(TRIM_ADJACENT);

        builder.push_default(StyleProperty::Locale(Some(language.parse().unwrap())));
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        env.with_name(name).check_layout_snapshot(&layout);
    }
}

#[test]
fn text_spacing_trim_and_style_features() {
    let mut env = TestEnv::new(test_name!(), None);
    let text = "「「「水」」」";
    let mut builder = env.ranged_builder(text);
    builder.push_default(FontFamily::Source("'Noto Sans CJK SC', Roboto".into()));
    builder.push_default(TRIM_ADJACENT);
    // Disable `halt` on the middle pair of brackets (each character is three UTF-8 bytes).
    let off = FontFeatures::List(vec![FontFeature::new(Tag::new(b"halt"), 0)].into());
    builder.push(StyleProperty::FontFeatures(off.clone()), 3..6);
    builder.push(StyleProperty::FontFeatures(off), 15..18);
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    env.with_name("halt_off_subrange")
        .check_layout_snapshot(&layout);
}

#[test]
fn text_spacing_trim_close_open() {
    let mut env = TestEnv::new(test_name!(), None);
    let text = "」「";
    for (close, open, name) in [
        (20., 40., "smaller_close"),
        (40., 40., "equal"),
        (40., 20., "smaller_open"),
    ] {
        let mut builder = env.ranged_builder(text);
        builder.push_default(FontFamily::Source("'Noto Sans CJK SC'".into()));
        builder.push_default(TRIM_ADJACENT);
        builder.push_default(StyleProperty::FontSize(close));
        builder.push(StyleProperty::FontSize(open), '」'.len_utf8()..);
        let mut layout = builder.build(text);
        layout.break_all_lines(Some(80.));
        env.with_name(name)
            .check_cluster_snapshot(&layout, text, 12.);
    }
}
