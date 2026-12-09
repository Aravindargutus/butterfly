// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The vocabulary every other module shares: kinds, status classes,
//! obligations, outcomes, settings and levels.

use serde::{Deserialize, Serialize};
use std::fmt;

/// What a record is, once its container, `type` and `derived` flag have
/// been resolved (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    System,
    HighLevel,
    LowLevel,
    TestCase,
    TestProcedure,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::System, Kind::HighLevel, Kind::LowLevel, Kind::TestCase, Kind::TestProcedure];

    pub fn name(self) -> &'static str {
        match self {
            Kind::System => "system",
            Kind::HighLevel => "high-level",
            Kind::LowLevel => "low-level",
            Kind::TestCase => "test-case",
            Kind::TestProcedure => "test-procedure",
        }
    }

    /// The short name the design and the level table use.
    pub fn short(self) -> &'static str {
        match self {
            Kind::System => "SYS",
            Kind::HighLevel => "HLR",
            Kind::LowLevel => "LLR",
            Kind::TestCase => "TC",
            Kind::TestProcedure => "TP",
        }
    }

    pub fn is_requirement(self) -> bool {
        matches!(self, Kind::System | Kind::HighLevel | Kind::LowLevel)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Where a status puts a record (§6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// Under change control; must be discharged, and can discharge.
    Active,
    /// Approved, but its implementation is not expected yet.
    Planned,
    /// Traced and shown; discharges nothing.
    Draft,
    /// A tombstone: excluded from every obligation.
    Retired,
    /// A status the configuration does not name (`TR-I-04`). Treated like a
    /// draft -- shown, discharging nothing -- and the error fails the check.
    Unknown,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Active => "active",
            Class::Planned => "planned",
            Class::Draft => "draft",
            Class::Retired => "retired",
            Class::Unknown => "unknown",
        }
    }
}

/// One thing that has to be true of one item (§6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Obligation {
    SysDown,
    HlrUp,
    HlrDown,
    LlrUp,
    LlrCode,
    ReqNormal,
    ReqRob,
    ReqOther,
    TcTp,
    TpCases,
    TcRun,
    TpRun,
    CodeReq,
}

impl Obligation {
    pub const ALL: [Obligation; 13] = [
        Obligation::SysDown,
        Obligation::HlrUp,
        Obligation::HlrDown,
        Obligation::LlrUp,
        Obligation::LlrCode,
        Obligation::ReqNormal,
        Obligation::ReqRob,
        Obligation::ReqOther,
        Obligation::TcTp,
        Obligation::TpCases,
        Obligation::TcRun,
        Obligation::TpRun,
        Obligation::CodeReq,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Obligation::SysDown => "O-SYS-DOWN",
            Obligation::HlrUp => "O-HLR-UP",
            Obligation::HlrDown => "O-HLR-DOWN",
            Obligation::LlrUp => "O-LLR-UP",
            Obligation::LlrCode => "O-LLR-CODE",
            Obligation::ReqNormal => "O-REQ-NORMAL",
            Obligation::ReqRob => "O-REQ-ROB",
            Obligation::ReqOther => "O-REQ-OTHER",
            Obligation::TcTp => "O-TC-TP",
            Obligation::TpCases => "O-TP-CASES",
            Obligation::TcRun => "O-TC-RUN",
            Obligation::TpRun => "O-TP-RUN",
            Obligation::CodeReq => "O-CODE-REQ",
        }
    }

    pub fn parse(s: &str) -> Option<Obligation> {
        Obligation::ALL.into_iter().find(|o| o.id() == s)
    }

    /// Decided from the evidence or the results, never from the YAML alone.
    /// With neither given, these are *not checked* (T1).
    pub fn needs_evidence(self) -> bool {
        matches!(self, Obligation::LlrCode | Obligation::TcRun | Obligation::TpRun | Obligation::CodeReq)
    }

    /// The kind whose records discharge this obligation, if any (§6.3.1: an
    /// explicit `required` makes it a required kind for `TR-S-02`).
    pub fn discharged_by(self) -> Option<Kind> {
        match self {
            Obligation::SysDown | Obligation::LlrUp => Some(Kind::HighLevel),
            Obligation::HlrUp => Some(Kind::System),
            Obligation::HlrDown => Some(Kind::LowLevel),
            Obligation::ReqNormal | Obligation::ReqRob => Some(Kind::TestCase),
            Obligation::TcTp => Some(Kind::TestProcedure),
            Obligation::LlrCode | Obligation::ReqOther | Obligation::TpCases | Obligation::TcRun | Obligation::TpRun | Obligation::CodeReq => None,
        }
    }
}

impl fmt::Display for Obligation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for Obligation {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

/// Exactly one per obligation (§6.2). "Not checked" is never a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Satisfied,
    Declared,
    Gap,
    NotChecked,
    NotApplicable,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Satisfied => "satisfied",
            Outcome::Declared => "declared",
            Outcome::Gap => "gap",
            Outcome::NotChecked => "not checked",
            Outcome::NotApplicable => "not applicable",
        }
    }
}

/// How much an obligation matters under a profile (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Setting {
    Required,
    Warn,
    Off,
}

impl Setting {
    pub fn parse(s: &str) -> Option<Setting> {
        match s {
            "required" => Some(Setting::Required),
            "warn" => Some(Setting::Warn),
            "off" => Some(Setting::Off),
            _ => None,
        }
    }
}

/// The assigned software level. Required, with no default (D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Level {
    A,
    B,
    C,
    D,
}

impl Level {
    pub fn parse(s: &str) -> Option<Level> {
        match s {
            "A" => Some(Level::A),
            "B" => Some(Level::B),
            "C" => Some(Level::C),
            "D" => Some(Level::D),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Level::A => "A",
            Level::B => "B",
            Level::C => "C",
            Level::D => "D",
        }
    }
}

/// The two built-in profiles (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Development,
    Release,
}

impl Profile {
    pub fn parse(s: &str) -> Option<Profile> {
        match s {
            "development" => Some(Profile::Development),
            "release" => Some(Profile::Release),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Profile::Development => "development",
            Profile::Release => "release",
        }
    }
}
