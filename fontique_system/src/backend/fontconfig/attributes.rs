// Copyright 2025 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Values from <https://www.freedesktop.org/software/fontconfig/fontconfig-user.html>.

use crate::{FontStyle, FontWeight, FontWidth};

pub(super) fn weight_from_fontconfig(weight: i32) -> FontWeight {
    // (OpenType, Fontconfig) weights, sorted by Fontconfig value.
    const MAP: &[(i32, i32)] = &[
        (0, 0),
        (100, 0),
        (200, 40),
        (300, 50),
        (350, 55),
        (380, 75),
        (400, 80),
        (500, 100),
        (600, 180),
        (700, 200),
        (800, 205),
        (900, 210),
        (950, 215),
    ];

    for i in 1..MAP.len() {
        let (ot_b, fc_b) = MAP[i];
        if weight == fc_b {
            return FontWeight::new(ot_b as f32);
        }

        if weight < fc_b {
            let weight = weight as f32;
            let fc_b = fc_b as f32;
            let ot_b = ot_b as f32;

            let (ot_a, fc_a) = MAP[i - 1];
            let fc_a = fc_a as f32;
            let ot_a = ot_a as f32;

            let t = (weight - fc_a) / (fc_b - fc_a);
            return FontWeight::new(ot_a + (ot_b - ot_a) * t);
        }
    }

    FontWeight::EXTRA_BLACK
}

pub(super) fn width_from_fontconfig(width: i32) -> FontWidth {
    match width {
        50 => FontWidth::ULTRA_CONDENSED,
        63 => FontWidth::EXTRA_CONDENSED,
        75 => FontWidth::CONDENSED,
        87 => FontWidth::SEMI_CONDENSED,
        100 => FontWidth::NORMAL,
        113 => FontWidth::SEMI_EXPANDED,
        125 => FontWidth::EXPANDED,
        150 => FontWidth::EXTRA_EXPANDED,
        200 => FontWidth::ULTRA_EXPANDED,
        _ => FontWidth::from_ratio(width as f32 / 100.0),
    }
}

pub(super) fn style_from_fontconfig(slant: i32) -> FontStyle {
    match slant {
        100 => FontStyle::Italic,
        110 => FontStyle::Oblique(None),
        _ => FontStyle::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_from_fontconfig_matches_standard_values() {
        for (fc, expected) in [
            (50, FontWidth::ULTRA_CONDENSED),
            (63, FontWidth::EXTRA_CONDENSED),
            (75, FontWidth::CONDENSED),
            (87, FontWidth::SEMI_CONDENSED),
            (100, FontWidth::NORMAL),
            (113, FontWidth::SEMI_EXPANDED),
            (125, FontWidth::EXPANDED),
            (150, FontWidth::EXTRA_EXPANDED),
            (200, FontWidth::ULTRA_EXPANDED),
        ] {
            assert_eq!(
                width_from_fontconfig(fc),
                expected,
                "unexpected width for Fontconfig value {fc}"
            );
        }
    }

    #[test]
    fn style_from_fontconfig_matches_standard_values() {
        assert_eq!(style_from_fontconfig(0), FontStyle::Normal);
        assert_eq!(style_from_fontconfig(100), FontStyle::Italic);
        assert_eq!(style_from_fontconfig(110), FontStyle::Oblique(None));
    }

    #[test]
    fn weight_from_fontconfig_interpolates_monotonically() {
        let demilight = weight_from_fontconfig(55);
        assert!(demilight > FontWeight::LIGHT, "demilight > light");
        assert!(demilight < FontWeight::NORMAL, "demilight < normal");

        let book = weight_from_fontconfig(75);
        assert!(book > demilight, "book > demilight");
        assert!(book < FontWeight::NORMAL, "book < normal");

        let extrablack = weight_from_fontconfig(215);
        assert!(extrablack > FontWeight::BLACK, "extrablack > black");
    }
}
