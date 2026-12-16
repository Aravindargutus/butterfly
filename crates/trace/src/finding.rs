// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A validation finding: one `TR-*` code about one record, file or set.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// `TR-I-03`, `TR-L-01`, ...
    pub code: &'static str,
    pub severity: Severity,
    /// The record it is about, when it is about one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The file: a record file relative to the configuration's directory;
    /// for a finding about code, a source file relative to the source root.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// One-based byte column for a finding about a source tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    pub message: String,
}

impl Finding {
    pub fn error(code: &'static str, message: impl Into<String>) -> Finding {
        Finding { code, severity: Severity::Error, id: None, file: None, line: None, column: None, message: message.into() }
    }
    pub fn warning(code: &'static str, message: impl Into<String>) -> Finding {
        Finding { code, severity: Severity::Warning, ..Finding::error(code, message) }
    }
    pub fn on(mut self, id: &str) -> Finding {
        self.id = Some(id.to_string());
        self
    }
    pub fn at(mut self, file: &str, line: usize) -> Finding {
        self.file = Some(file.to_string());
        self.line = Some(line);
        self
    }
    pub fn column(mut self, column: u32) -> Finding {
        self.column = Some(column);
        self
    }
    pub fn in_file(mut self, file: &str) -> Finding {
        self.file = Some(file.to_string());
        self
    }
}
