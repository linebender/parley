// Copyright 2021 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use alloc::vec::Vec;

use fontique::Collection;

use fontique::{FontId, SourceCache};

/// A font database/cache (wrapper around a Fontique [`Collection`] and [`SourceCache`]).
///
/// This type is designed to be a global resource with only one per-application (or per-thread).
#[derive(Default, Clone)]
pub struct FontContext {
    pub collection: Collection,
    pub source_cache: SourceCache,
    /// Deferred fonts ([`Collection::register_deferred_font`]) requested by layouts, without
    /// duplicates. See also [`Self::drain_font_requests`].
    pub(crate) font_requests: Vec<FontId>,
}

impl FontContext {
    /// Create a new `FontContext`, discovering system fonts if available.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new `FontContext` from the given `collection` and `source_cache`.
    pub fn from_parts(collection: Collection, source_cache: SourceCache) -> Self {
        Self {
            collection,
            source_cache,
            font_requests: Vec::new(),
        }
    }

    /// Returns the identifiers of the [deferred fonts](Collection::register_deferred_font) layouts
    /// requested since the last call to this method.
    ///
    /// Later layouts can request the same fonts again, until their data is
    /// [supplied](Collection::supply_deferred_font) or they are
    /// [unregistered](Collection::unregister_font).
    pub fn drain_font_requests(&mut self) -> impl Iterator<Item = FontId> + '_ {
        self.font_requests.drain(..)
    }
}

/// Adds `id` to [`FontContext::font_requests`].
pub(crate) fn request_font(font_requests: &mut Vec<FontId>, id: FontId) {
    if !font_requests.contains(&id) {
        font_requests.push(id);
    }
}
