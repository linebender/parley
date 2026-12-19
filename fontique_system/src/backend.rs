// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::{Face, GenericFamily};

#[derive(Default)]
pub(crate) struct Discovery {
    pub(crate) families: DiscoveredFamilies,
    pub(crate) generics: Vec<(GenericFamily, String)>,
    pub(crate) deduplicate_generics: bool,
    pub(crate) backend: Option<Backend>,
}

pub(crate) enum DiscoveredFamilies {
    #[allow(dead_code, reason = "Constructed by eager backends and unit tests.")]
    Eager(Vec<DiscoveredFace>),
    #[allow(dead_code, reason = "Constructed by lazy backends and unit tests.")]
    Lazy(Vec<DiscoveredFamily>),
}

impl Default for DiscoveredFamilies {
    fn default() -> Self {
        Self::Eager(Vec::new())
    }
}

#[allow(dead_code, reason = "Constructed by eager backends and unit tests.")]
pub(crate) struct DiscoveredFace {
    #[cfg(target_os = "android")]
    pub(crate) postscript_name: String,
    pub(crate) family: String,
    pub(crate) aliases: Vec<String>,
    pub(crate) face: Face,
}

#[allow(dead_code, reason = "Constructed by lazy backends and unit tests.")]
pub(crate) struct DiscoveredFamily {
    pub(crate) name: String,
    pub(crate) aliases: Vec<String>,
}

#[cfg(not(target_os = "android"))]
pub(crate) fn load() -> std::io::Result<crate::SystemFonts> {
    discover().map(crate::SystemFonts::from_discovery)
}

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub(crate) use android::{Backend, load};

#[cfg(target_os = "windows")]
mod dwrite;
#[cfg(target_os = "windows")]
pub(crate) use dwrite::{Backend, discover};

#[cfg(target_vendor = "apple")]
mod coretext;
#[cfg(target_vendor = "apple")]
pub(crate) use coretext::{Backend, discover};

// OpenHarmony reports `target_os = "linux"` but ships no Fontconfig library.
#[cfg(all(
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ),
    not(target_env = "ohos"),
))]
mod fontconfig;
#[cfg(all(
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ),
    not(target_env = "ohos"),
))]
pub(crate) use fontconfig::{Backend, discover};

#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "windows",
    all(
        any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly",
        ),
        not(target_env = "ohos"),
    ),
)))]
mod unsupported;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "windows",
    all(
        any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly",
        ),
        not(target_env = "ohos"),
    ),
)))]
pub(crate) use unsupported::{Backend, discover};
