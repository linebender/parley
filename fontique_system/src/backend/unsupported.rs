// Copyright 2026 the Parley Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::io;

use super::Discovery;
use crate::{Face, FamilyIndex, Language, Script, SystemFonts};

#[derive(Debug)]
pub(crate) struct Backend;

pub(crate) fn discover() -> io::Result<Discovery> {
    Err(io::ErrorKind::Unsupported.into())
}

impl Backend {
    pub(crate) fn faces(&self, _family_name: &str) -> Vec<Face> {
        Vec::new()
    }

    pub(crate) fn fallback(
        &self,
        _catalog: &SystemFonts,
        _script: Script,
        _language: Option<Language>,
    ) -> Option<FamilyIndex> {
        None
    }

    pub(crate) fn fallback_for_text(
        &self,
        _text: &str,
        _language: Option<Language>,
    ) -> Option<String> {
        None
    }
}
