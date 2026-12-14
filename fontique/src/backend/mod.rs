// Copyright 2024 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! System backends.

#[cfg(feature = "system")]
#[path = "catalog.rs"]
mod system;

#[cfg(feature = "system")]
use super::{FallbackKey, FamilyId, FamilyInfo, FontInfo, GenericFamily, source::SourcePathMap};
use super::{family_name::FamilyNameMap, generic::GenericFamilyMap};

pub(crate) use system::SystemFonts;

#[cfg(not(feature = "system"))]
mod system {
    use super::{FamilyNameMap, GenericFamilyMap};
    use alloc::sync::Arc;

    #[derive(Default)]
    pub(crate) struct SystemFonts {
        pub(crate) name_map: Arc<FamilyNameMap>,
        pub(crate) generic_families: Arc<GenericFamilyMap>,
    }

    impl SystemFonts {
        pub(crate) fn new() -> Self {
            Self::default()
        }
    }
}
