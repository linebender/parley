// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Soft hyphen tests.
//!
//! Tests that a soft hyphen renders as a visible hyphen only when a line break is taken there.

use crate::test_name;
use crate::util::{ColorBrush, TestEnv};
use parley::{BreakReason, Layout};

fn build(env: &mut TestEnv, text: &str, max_advance: impl Into<Option<f32>>) -> Layout<ColorBrush> {
    let builder = env.ranged_builder(text);
    let mut layout = builder.build(text);
    layout.break_all_lines(max_advance.into());
    layout
}

fn max_advance_fitting(env: &mut TestEnv, text: &str) -> f32 {
    build(env, text, None).width() + 0.1
}

#[test]
fn soft_hyphen_break_renders_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "soft\u{AD}hyphen";
    let max_advance = max_advance_fitting(&mut env, "soft-");
    let layout = build(&mut env, text, max_advance);

    assert_eq!(layout.get(0).unwrap().break_reason(), BreakReason::Regular);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_break_by_length_renders_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "soft\u{AD}hyphen";
    let mut layout = build(&mut env, text, None);
    let mut breaker = layout.break_lines();
    breaker.break_next_with_length(5);
    breaker.break_next_with_length(6);
    breaker.finish();

    let line = layout.get(0).unwrap();
    assert_eq!(line.break_reason(), BreakReason::Regular);
    assert_eq!(
        line.metrics().advance,
        build(&mut env, "soft\u{2010}", None).width()
    );

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_invisible_when_line_fits() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "soft\u{AD}hyphen";
    let max_advance = max_advance_fitting(&mut env, "softhyphen");
    let layout = build(&mut env, text, max_advance);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_break_mid_paragraph_renders_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "a soft\u{AD}hyphen word";
    let max_advance = max_advance_fitting(&mut env, "a soft-");
    let layout = build(&mut env, text, max_advance);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_word_broken_at_space_renders_no_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "a soft\u{AD}hyphen word";
    let max_advance = max_advance_fitting(&mut env, "a softhyphen");
    let layout = build(&mut env, text, max_advance);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphens_at_text_edges_render_nothing() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "\u{AD}soft hyphen\u{AD}";
    let max_advance = max_advance_fitting(&mut env, "hyphen");
    let layout = build(&mut env, text, max_advance);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_consecutive_render_single_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "soft\u{AD}\u{AD}hyphen";
    let max_advance = max_advance_fitting(&mut env, "soft-");
    let layout = build(&mut env, text, max_advance);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_before_hard_break_renders_no_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "soft\u{AD}\nhyphen";
    let layout = build(&mut env, text, None);

    assert_eq!(layout.get(0).unwrap().break_reason(), BreakReason::Explicit);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_after_space_renders_no_hyphen() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "word \u{AD}next";
    let max_advance = max_advance_fitting(&mut env, "word ");
    let word_width = build(&mut env, "word", None).width();
    let layout = build(&mut env, text, max_advance);

    let metrics = layout.get(0).unwrap().metrics();
    assert_eq!(metrics.advance - metrics.hanging_advance, word_width);

    env.check_layout_snapshot(&layout);
}

#[test]
fn soft_hyphen_lines_never_overflow() {
    let mut env = TestEnv::new(test_name!(), None);

    let text = "i\u{AD}i\u{AD}i\u{AD}ii";
    let max_advance = max_advance_fitting(&mut env, "iii");
    let layout = build(&mut env, text, max_advance);

    for line in layout.lines() {
        assert!(line.metrics().advance <= max_advance);
    }

    env.check_layout_snapshot(&layout);
}
