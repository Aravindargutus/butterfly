// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly init`: set Butterfly up on a project as it is laid out
//! (Module 01A, BF-SETUP-080 to -082).
//!
//! It reads the project and proposes; it changes nothing until the plan it
//! shows is approved, and then only what the plan lists:
//!
//! - **Discovery is read-only.** The CMake builds configured for this
//!   source root, the tests each one registers (read from its
//!   `CTestTestfile.cmake`, never guessed from file names), the executables
//!   those tests run, YAML files holding trace records, and any `[trace]`
//!   section already in `butterfly.toml`. It runs no CMake, CTest, build,
//!   test or Git hook; it asks Git only whether a path is ignored or a file
//!   committed.
//! - **Every ambiguity is a choice.** Two builds, two executables, records
//!   in more than one folder, no trace mode: each is named with the flag
//!   that settles it, and nothing is picked for the engineer. With choices
//!   unresolved it exits 2 and writes nothing.
//! - **Traceability is separate from coverage.** `--trace use` names the
//!   project's own record files in a new `[trace]` section; `--trace
//!   templates` creates commented, inert `.yaml.in` templates for the
//!   record families that are missing; `--trace skip` leaves trace alone.
//!   An existing `[trace]` section is never changed or cleared.
//! - **The plan is bound to what it saw.** It lists every directory and
//!   file it creates, with its bytes and SHA-256, and the `butterfly.toml`
//!   change as a diff. Its configuration digest covers the choices and the
//!   bytes; its plan digest adds everything it observed (the files it read,
//!   the names it expects absent, the directories it walks). The engineer
//!   approves the plan in the terminal, or CI approves the configuration
//!   with `--approve-config sha256:<digest>`. Before the first write the
//!   project is read again, and any change refuses the plan.
//! - **It only ever adds.** Directories and files are created exclusively,
//!   through descriptors that refuse a symlink, so nothing is replaced or
//!   written through; `butterfly.toml` is created, or has a `[trace]`
//!   section appended to it, last, and only if it is still the bytes the
//!   plan read. Ignore files, sources, tests, build scripts and Git are
//!   never touched. A failure stops, lists what was and was not done, and
//!   removes nothing: running `init` again proposes only what is missing.

use anyhow::{bail, Context, Result};
use butterfly_ingest::fsauth::{Entry, HeldDir};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

mod starter;

/// The revision of the templates' wording, part of what is approved.
pub const TEMPLATE_REVISION: &str = "butterfly-templates/1";
const SCHEMA: &str = "butterfly-init/1";
/// How deep discovery looks below the project root, and how many entries it
/// looks at, so that a huge tree is a refusal, not a hang.
const MAX_DEPTH: usize = 8;
const MAX_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceMode {
    Use,
    Templates,
    Skip,
}

impl std::str::FromStr for TraceMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "use" => Ok(TraceMode::Use),
            "templates" => Ok(TraceMode::Templates),
            "skip" => Ok(TraceMode::Skip),
            _ => Err(format!("{s:?} is not use, templates or skip")),
        }
    }
}

/// A trace record family, with its template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    System,
    HighLevel,
    LowLevel,
    Cases,
    Procedures,
}

const FAMILIES: [Family; 5] = [Family::System, Family::HighLevel, Family::LowLevel, Family::Cases, Family::Procedures];

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::System => "system",
            Family::HighLevel => "high-level",
            Family::LowLevel => "low-level",
            Family::Cases => "cases",
            Family::Procedures => "procedures",
        }
    }

    fn parse(s: &str) -> Option<Family> {
        FAMILIES.into_iter().find(|f| f.name() == s)
    }

    /// Where its template is proposed, until the engineer says otherwise.
    fn default_template(self) -> &'static str {
        match self {
            Family::System => "requirements/system/system.yaml.in",
            Family::HighLevel => "requirements/HLR/hlr.yaml.in",
            Family::LowLevel => "requirements/LLR/llr.yaml.in",
            Family::Cases => "verification/cases/cases.yaml.in",
            Family::Procedures => "verification/procedures/procedures.yaml.in",
        }
    }

    fn kind(self) -> butterfly_trace::model::Kind {
        use butterfly_trace::model::Kind;
        match self {
            Family::System => Kind::System,
            Family::HighLevel => Kind::HighLevel,
            Family::LowLevel => Kind::LowLevel,
            Family::Cases => Kind::TestCase,
            Family::Procedures => Kind::TestProcedure,
        }
    }

    /// The template: comments only, so that it is no record even if read.
    fn template(self, final_name: &str) -> String {
        let (title, container, body): (&str, &str, &[&str]) = match self {
            Family::System => (
                "system requirements",
                "requirements",
                &[
                    "- id: SYS-001              # unique; [trace.ids] system prefix, SYS- by default",
                    "  type: system",
                    "  status: proposed         # a status [trace.status] knows: proposed, approved, ...",
                    "  text: >                  # one statement with one \"shall\"",
                    "    The system shall ...",
                ],
            ),
            Family::HighLevel => (
                "high-level requirements",
                "requirements",
                &[
                    "- id: HLR-001",
                    "  type: high-level",
                    "  status: proposed",
                    "  parents: [SYS-001]       # the system requirements it refines",
                    "  verification_method: [test]   # test, analysis, review or inspection",
                    "  text: >",
                    "    The software shall ...",
                ],
            ),
            Family::LowLevel => (
                "low-level requirements",
                "requirements",
                &[
                    "- id: LLR-001",
                    "  type: low-level",
                    "  status: proposed",
                    "  parents: [HLR-001]",
                    "  verification_method: [test]",
                    "  text: >",
                    "    The function shall ...",
                    "  traceability:",
                    "    code: [\"src/file.c::function\"]   # the code that implements it",
                ],
            ),
            Family::Cases => (
                "test cases",
                "test_cases",
                &[
                    "- id: TC-001",
                    "  status: proposed",
                    "  verifies: [LLR-001]      # the requirements it verifies",
                    "  category: normal         # normal or robustness (then add robustness: ...)",
                    "  purpose: ...",
                    "  inputs: ...",
                    "  conditions: ...",
                    "  expected: ...",
                    "  pass_criteria: ...",
                ],
            ),
            Family::Procedures => (
                "test procedures",
                "test_procedures",
                &[
                    "- id: TP-001",
                    "  status: proposed",
                    "  implements: [TC-001]     # the test cases it carries out",
                    "  environment: ...",
                    "  steps: ...",
                    "  evaluation: ...",
                    "  executes:                # each registered test it runs, by its CTest name",
                    "    - test: { adapter: generic, id: your_ctest_test_name }",
                    "      cases: [TC-001]",
                ],
            ),
        };
        let mut t = format!(
            "# Butterfly template: {title} ({TEMPLATE_REVISION})\n\
             #\n\
             # This file is inactive. Butterfly reads no .yaml.in file, and nothing in\n\
             # it is a requirement, a link or a result. To use it, write your own\n\
             # records, save them as {final_name}, and select that file with\n\
             #   butterfly init --trace use\n\
             # which checks them with the trace record reader before proposing them.\n\
             #\n\
             # The shape, with placeholders to replace (remove the leading \"# \"):\n\
             #\n\
             # {container}:\n"
        );
        for l in body {
            t += &format!("#   {l}\n");
        }
        t
    }
}

/// What the engineer chose, on the command line.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The project root: the CMake source root, where `butterfly.toml` is.
    pub root: PathBuf,
    pub build: Option<PathBuf>,
    /// The executable the tests run, when they run more than one.
    pub target: Option<PathBuf>,
    /// Where `butterfly collect` is to write its run.
    pub out: Option<PathBuf>,
    pub trace: Option<TraceMode>,
    pub level: Option<String>,
    pub requirements: Vec<PathBuf>,
    pub cases: Vec<PathBuf>,
    pub procedures: Vec<PathBuf>,
    /// `FAMILY` or `FAMILY=PATH`.
    pub templates: Vec<String>,
    pub preview: bool,
    pub non_interactive: bool,
    pub approve_config: Option<String>,
    /// Offer the collection while butterfly.toml is uncommitted, as a
    /// diagnostic run approved on its own (Module 05 F4, V01).
    pub diagnostic: bool,
    /// `c` or `c++`: create a new project in `root`, a new or empty folder.
    pub starter: Option<String>,
    /// Starter options, each chosen on its own.
    pub sample_tests: bool,
    pub sample_tags: bool,
    pub ignore_file: bool,
    /// Only `cmake` and `ctest` are supported; anything else is refused.
    pub generator: Option<String>,
    pub runner: Option<String>,
}

impl Options {
    /// Sample code comes with sample tests or sample tags: they need code.
    fn sample_code(&self) -> bool {
        self.sample_tests || self.sample_tags
    }
}

/// One registered test: its CTest name, the program it runs, the
/// arguments it gives it, and the folder it runs in (its
/// `WORKING_DIRECTORY`, or else the folder of the file registering it, as
/// CTest runs it).
#[derive(Debug, Clone)]
struct Test {
    name: String,
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
}

/// Where a printed command carries the digest of the plan that printed
/// it: filled in when the steps are printed, since the digest binds the
/// command itself.
const PLAN_MARK: &str = "\u{1}plan\u{1}";

/// What the plan relied on, as it found it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Seen {
    File {
        path: String,
        sha256: String,
    },
    Absent {
        path: String,
    },
    Dir {
        path: String,
        dev: u64,
        ino: u64,
    },
    /// A tool the planned commands run, by its role, the path it is named
    /// by, and the digest of the file that path resolves to; `sha256` is
    /// empty when it cannot be read (BF-SETUP-005, case A09.02).
    Tool {
        role: String,
        path: String,
        sha256: String,
    },
    /// The commit the project's checkout is at (case A09.01).
    Revision {
        head: String,
    },
    /// A path `git status` lists in the project, with its status and the
    /// digest of its bytes (`None` when there are none to read).
    Change {
        path: String,
        status: String,
        sha256: Option<String>,
    },
}

impl Seen {
    fn json(&self) -> Value {
        match self {
            Seen::File { path, sha256 } => json!({ "path": path, "file": sha256 }),
            Seen::Absent { path } => json!({ "path": path, "absent": true }),
            Seen::Dir { path, dev, ino } => json!({ "path": path, "dir": format!("{dev}:{ino}") }),
            Seen::Tool { role, path, sha256 } => json!({ "tool": role, "path": path, "sha256": sha256 }),
            Seen::Revision { head } => json!({ "revision": head }),
            Seen::Change { path, status, sha256 } => json!({ "changed": path, "status": status, "sha256": sha256 }),
        }
    }

    /// What it is about: two observations with one key are of one input.
    fn key(&self) -> String {
        match self {
            Seen::File { path, .. } | Seen::Absent { path } | Seen::Dir { path, .. } => format!("file {path}"),
            Seen::Tool { role, .. } => format!("tool {role}"),
            Seen::Revision { .. } => "source revision".into(),
            Seen::Change { path, .. } => format!("source {path}"),
        }
    }

    /// What was observed of it, in words.
    fn describe(&self) -> String {
        let short = |h: &str| h.chars().take(12).collect::<String>();
        match self {
            Seen::File { sha256, .. } => format!("a file, SHA-256 {}", short(sha256)),
            Seen::Absent { .. } => "absent".into(),
            Seen::Dir { dev, ino, .. } => format!("a folder ({dev}:{ino})"),
            Seen::Tool { path, sha256, .. } if sha256.is_empty() => format!("{path}, unreadable"),
            Seen::Tool { path, sha256, .. } => format!("{path}, SHA-256 {}", short(sha256)),
            Seen::Revision { head } => format!("commit {}", short(head)),
            Seen::Change { status, sha256: Some(h), .. } => format!("{} ({}), SHA-256 {}", status_words(status), status.trim(), short(h)),
            Seen::Change { status, sha256: None, .. } => format!("{} ({})", status_words(status), status.trim()),
        }
    }
}

/// A `git status --porcelain` code in words.
fn status_words(code: &str) -> &'static str {
    match code.trim() {
        "??" => "untracked",
        c if c.contains('D') => "deleted",
        c if c.contains('A') => "added",
        c if c.contains('R') => "renamed",
        _ => "modified",
    }
}

/// Every input whose observation differs between two plans, by key, with
/// what it was and what it is now: the inputs a refusal names.
fn changed_inputs(was: &BTreeSet<Seen>, now: &BTreeSet<Seen>) -> Vec<String> {
    let mut keys: Vec<String> = was.symmetric_difference(now).map(Seen::key).collect();
    keys.sort();
    keys.dedup();
    let find = |set: &BTreeSet<Seen>, k: &str| -> String {
        let all: Vec<String> = set.iter().filter(|s| s.key() == k).map(Seen::describe).collect();
        if all.is_empty() {
            match k {
                _ if k.starts_with("source ") && k != "source revision" => "unchanged since the commit".into(),
                _ => "not there".into(),
            }
        } else {
            all.join("; ")
        }
    };
    keys.into_iter().map(|k| format!("{k}: was {}, now {}", find(was, &k), find(now, &k))).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Mkdir(String),
    Create {
        path: String,
        bytes: Vec<u8>,
        what: String,
    },
    /// `butterfly.toml`: created (`before` None), or `append` added to the
    /// end of the bytes whose digest is `before`.
    Settings {
        before: Option<String>,
        append: String,
    },
}

/// Everything `init` decided from the options and what it found.
#[derive(Debug, Default)]
struct Plan {
    root: PathBuf,
    lines: Vec<String>,
    notes: Vec<String>,
    unresolved: Vec<String>,
    /// Refusals: a choice that cannot be honoured as given.
    refused: Vec<String>,
    ops: Vec<Op>,
    seen: BTreeSet<Seen>,
    config: Value,
    next: Vec<String>,
    /// The commands the plan approves for the engineer to run, each its
    /// argument vector, working folder and the environment it reads: bound
    /// in the plan digest (BF-SETUP-005, case A01).
    commands: Vec<Value>,
    /// A starter's new folder, under `root`: nothing but what the plan
    /// writes may be in it, checked before each write.
    exclusive: Option<String>,
}

impl Plan {
    fn config_digest(&self) -> String {
        format!("sha256:{}", crate::collect::sha256_hex(self.config.to_string().as_bytes()))
    }

    fn digest(&self) -> String {
        let ops: Vec<Value> = self.ops.iter().map(op_json).collect();
        let seen: Vec<Value> = self.seen.iter().map(Seen::json).collect();
        let v = json!({ "schema": SCHEMA, "configuration": self.config_digest(), "observed": seen, "operations": ops, "commands": self.commands });
        format!("sha256:{}", crate::collect::sha256_hex(v.to_string().as_bytes()))
    }
}

fn op_json(o: &Op) -> Value {
    match o {
        Op::Mkdir(p) => json!({ "mkdir": p }),
        Op::Create { path, bytes, .. } => json!({ "create": path, "sha256": crate::collect::sha256_hex(bytes) }),
        Op::Settings { before, append } => json!({ "settings": "butterfly.toml", "before": before, "append": crate::collect::sha256_hex(append.as_bytes()) }),
    }
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `p` relative to `root`, written with `/`, when it is inside it.
fn rel(root: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(root).ok()?;
    Some(if r.as_os_str().is_empty() { ".".into() } else { r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/") })
}

/// `p` as the plan names it: relative to the root, with `..` for a path
/// beside it, so that the plan says the same of a project moved with its
/// build; whole only when the two share nothing but `/`.
fn shown(root: &Path, p: &Path) -> String {
    if let Some(r) = rel(root, p) {
        return r;
    }
    let (a, b): (Vec<_>, Vec<_>) = (root.components().collect(), p.components().collect());
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common <= 1 {
        return p.display().to_string();
    }
    let mut parts: Vec<String> = vec!["..".into(); a.len() - common];
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

/// A destination the engineer gave, or a default: relative, inside the
/// root, with no `.` or `..` and no empty part.
fn destination(s: &str) -> Result<String, String> {
    let p = Path::new(s);
    if s.is_empty() || p.is_absolute() {
        return Err(format!("{s:?}: give a path relative to the project root"));
    }
    let mut parts = Vec::new();
    for c in p.components() {
        match c {
            Component::Normal(n) => parts.push(n.to_string_lossy().into_owned()),
            _ => return Err(format!("{s:?}: a path with `.` or `..` in it could leave the project root; name the folder directly")),
        }
    }
    Ok(parts.join("/"))
}

/// The commands in a CMake script: their names and arguments, with bracket
/// and quoted arguments read as CMake reads them. Enough for the
/// `add_test` and `subdirs` calls CMake writes in `CTestTestfile.cmake`.
fn cmake_commands(text: &str) -> Vec<(String, Vec<String>)> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let bracket = |i: usize| -> Option<(usize, usize)> {
        // `[` `=`* `[`: the number of `=`, and where the content starts
        if b.get(i) != Some(&b'[') {
            return None;
        }
        let mut j = i + 1;
        while b.get(j) == Some(&b'=') {
            j += 1;
        }
        (b.get(j) == Some(&b'[')).then_some((j - i - 1, j + 1))
    };
    while i < b.len() {
        let c = b[i];
        if c == b'#' {
            if let Some((eq, start)) = bracket(i + 1) {
                let close = format!("]{}]", "=".repeat(eq));
                i = text[start..].find(&close).map_or(b.len(), |k| start + k + close.len());
            } else {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let name = text[s..i].to_ascii_lowercase();
            while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
            if b.get(i) != Some(&b'(') {
                continue;
            }
            i += 1;
            let mut args = Vec::new();
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b' ' | b'\t' | b'\n' | b'\r' => i += 1,
                    b')' if depth == 0 => {
                        i += 1;
                        break;
                    }
                    b'#' => {
                        while i < b.len() && b[i] != b'\n' {
                            i += 1;
                        }
                    }
                    b'"' => {
                        let mut s = String::new();
                        i += 1;
                        while i < b.len() && b[i] != b'"' {
                            if b[i] == b'\\' && i + 1 < b.len() {
                                i += 1;
                                s.push(match b[i] {
                                    b'n' => '\n',
                                    b't' => '\t',
                                    b'r' => '\r',
                                    o => o as char,
                                });
                                i += 1;
                            } else {
                                let ch = text[i..].chars().next().unwrap();
                                s.push(ch);
                                i += ch.len_utf8();
                            }
                        }
                        i += 1;
                        args.push(s);
                    }
                    b'[' if bracket(i).is_some() => {
                        let (eq, start) = bracket(i).unwrap();
                        let close = format!("]{}]", "=".repeat(eq));
                        let end = text[start..].find(&close).map_or(b.len(), |k| start + k);
                        args.push(text[start..end].to_string());
                        i = (end + close.len()).min(b.len());
                    }
                    _ => {
                        let s = i;
                        while i < b.len() && !b" \t\n\r()\"#".contains(&b[i]) {
                            i += 1;
                        }
                        if i == s {
                            // a parenthesis inside the arguments
                            depth += if b[i] == b'(' { 1 } else { -1 };
                            i += 1;
                        } else {
                            args.push(text[s..i].to_string());
                        }
                    }
                }
            }
            out.push((name, args));
            continue;
        }
        i += 1;
    }
    out
}

/// The tests a configured build registers, read from its
/// `CTestTestfile.cmake` and those of the directories it lists, and the
/// files read on the way.
/// A registration file and its bytes, `None` when it cannot be read.
type Registration = (PathBuf, Option<Vec<u8>>);

/// What a build's CTest registration files say, read without running
/// CMake or CTest.
struct Registrations {
    files: Vec<Registration>,
    tests: Vec<Test>,
    /// What in them is not read statically -- an `include` (CMake's
    /// TEST_INCLUDE_FILES, test discovery), a condition, a variable --
    /// with the file it is in: what such a file registers, or how it runs
    /// a test, is known only to CTest (review of 5932207).
    unmodelled: Vec<String>,
}

/// The CTest registration files of a build, from its top folder through
/// every `subdirs`, each with its bytes (`None` when it cannot be read),
/// the tests they register, and what in them is not read statically.
fn registrations(build: &Path) -> Registrations {
    let mut r = Registrations { files: Vec::new(), tests: Vec::new(), unmodelled: Vec::new() };
    let mut todo = vec![build.to_path_buf()];
    let mut visited = BTreeSet::new();
    while let Some(dir) = todo.pop() {
        if !visited.insert(dir.clone()) || visited.len() > 1000 {
            continue;
        }
        let file = dir.join("CTestTestfile.cmake");
        let bytes = std::fs::read(&file).ok();
        if let Some(b) = &bytes {
            let shown = file.strip_prefix(build).unwrap_or(&file).display().to_string();
            let mut cwd: BTreeMap<String, PathBuf> = BTreeMap::new();
            let first = r.tests.len();
            for (name, args) in cmake_commands(&String::from_utf8_lossy(b)) {
                if args.iter().any(|a| a.contains("${")) {
                    r.unmodelled.push(format!("{shown}: {name}() reads a variable"));
                    continue;
                }
                match name.as_str() {
                    "add_test" if args.len() >= 2 => r.tests.push(Test { name: args[0].clone(), program: PathBuf::from(&args[1]), args: args[2..].to_vec(), cwd: dir.clone() }),
                    "subdirs" => todo.extend(args.iter().map(|a| dir.join(a))),
                    "set_tests_properties" => {
                        let Some(at) = args.iter().position(|a| a == "PROPERTIES") else {
                            r.unmodelled.push(format!("{shown}: set_tests_properties() with no PROPERTIES"));
                            continue;
                        };
                        for kv in args[at + 1..].chunks(2) {
                            if let [k, v] = kv {
                                if k == "WORKING_DIRECTORY" {
                                    for t in &args[..at] {
                                        cwd.insert(t.clone(), PathBuf::from(v));
                                    }
                                }
                            }
                        }
                    }
                    // a file CTest includes (TEST_INCLUDE_FILES, test
                    // discovery) is digested with the rest, so a change to
                    // it is seen; what it registers stays unmodelled
                    "include" if !args.is_empty() => {
                        let inc = dir.join(&args[0]);
                        r.unmodelled.push(format!("{shown}: include({})", args.join(" ")));
                        r.files.push((inc.clone(), std::fs::read(&inc).ok()));
                    }
                    other => r.unmodelled.push(format!("{shown}: {other}({})", args.join(" "))),
                }
            }
            for t in &mut r.tests[first..] {
                if let Some(d) = cwd.get(&t.name) {
                    t.cwd = d.clone();
                }
            }
        }
        r.files.push((file, bytes));
    }
    r
}

fn registered_tests(build: &Path, seen: &mut BTreeSet<Seen>, root: &Path) -> Result<Vec<Test>> {
    let Registrations { files, tests, .. } = registrations(build);
    for (file, bytes) in files {
        seen.insert(match bytes {
            Some(b) => Seen::File { path: shown(root, &file), sha256: sha(&b) },
            None => Seen::Absent { path: shown(root, &file) },
        });
    }
    Ok(tests)
}

/// Whether a build is built for coverage: the coverage options in its
/// cached C or C++ flags, or in any command of its compilation database.
fn instrumented(build: &Path, target: &Path) -> bool {
    // the tested executable's own bytes: another target built for coverage
    // does not make it one (self-review of dca5b00, P2-7)
    if let Some(yes) = std::fs::read(target).ok().and_then(|b| butterfly_ingest::equivalence::instrumented_executable(&b)) {
        return yes;
    }
    let cache = std::fs::read_to_string(build.join("CMakeCache.txt")).unwrap_or_default();
    ["CMAKE_C_FLAGS", "CMAKE_CXX_FLAGS"].iter().any(|k| {
        cache_value(&cache, k).is_some_and(|v| butterfly_ingest::equivalence::shell_words(&v).iter().any(|w| butterfly_ingest::equivalence::INSTRUMENTATION.contains(&w.as_str())))
    })
}

/// `p` made absolute as the file system resolves it: its folder
/// canonical, its own name kept (it need not exist yet).
fn resolved_path(p: &Path) -> Result<PathBuf, String> {
    let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let name = abs.file_name().ok_or_else(|| format!("{} names no file or folder", p.display()))?;
    let parent = abs.parent().ok_or_else(|| format!("{} has no folder", p.display()))?;
    Ok(std::fs::canonicalize(parent).map_err(|e| format!("{}: {e}", parent.display()))?.join(name))
}

/// The collection of `build` into `out` as a description and its digest:
/// what init binds in the plan with the settings it will leave, and what
/// collect computes from what is there now before running anything
/// (case A24). It holds the build, the run folder, the selected tests by
/// name, every CTest registration file by digest (a test registered,
/// changed or removed changes it), the one executable they run by digest,
/// the tools a collection runs ([`crate::collect::run_tools`]) by digest,
/// `LLVM_BIN`, `--llvm-bin`, the configuration given, and the project's
/// project configuration it is given (`--config`) by digest. Not the
/// source revision: the setup is committed between the two.
pub(crate) fn operation(build: &Path, out: &Path, tests: &[String], config: Option<&Path>, llvm_bin: Option<&Path>, settings: Option<&[u8]>) -> Result<(Value, String), String> {
    let build = std::fs::canonicalize(build).map_err(|e| format!("the build {}: {e}", build.display()))?;
    let cache = std::fs::read(build.join("CMakeCache.txt")).map_err(|e| format!("{}/CMakeCache.txt: {e}", build.display()))?;
    let cache = String::from_utf8_lossy(&cache).into_owned();
    let out = resolved_path(out)?;
    let Registrations { files, tests: all, unmodelled } = registrations(&build);
    if let Some(u) = unmodelled.first() {
        return Err(format!(
            "the build's CTest files say something init does not read without running CTest ({u}), so the command and folder each test runs with cannot be checked"
        ));
    }
    let selected: Vec<&Test> = all.iter().filter(|t| tests.is_empty() || tests.contains(&t.name)).collect();
    if let Some(missing) = tests.iter().find(|n| !all.iter().any(|t| &t.name == *n)) {
        return Err(format!("the build registers no test named {missing}"));
    }
    let programs: BTreeSet<PathBuf> = selected.iter().map(|t| std::fs::canonicalize(&t.program).unwrap_or_else(|_| t.program.clone())).collect();
    let [exe] = programs.iter().collect::<Vec<_>>()[..] else {
        return Err(format!("the selected tests run {} programs, not one", programs.len()));
    };
    let exe_sha = std::fs::read(exe).map(|b| sha(&b)).map_err(|e| format!("the executable {} cannot be read: {e}", exe.display()))?;
    let mut names: Vec<&str> = selected.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).display().to_string();
    let mut commands: Vec<Value> = selected.iter().map(|t| json!({ "test": t.name, "program": canon(&t.program), "args": t.args, "cwd": canon(&t.cwd) })).collect();
    commands.sort_by(|a, b| a["test"].as_str().cmp(&b["test"].as_str()));
    let registered: Vec<Value> =
        files.iter().map(|(f, b)| json!({ "path": f.strip_prefix(&build).unwrap_or(f).display().to_string(), "sha256": b.as_ref().map(|b| sha(b)) })).collect();
    let tools: Vec<Value> = crate::collect::run_tools(&cache, &build, llvm_bin)
        .into_iter()
        .map(|(role, path)| {
            let sha256 = path.as_ref().and_then(|p| std::fs::read(p).ok()).map(|b| sha(&b));
            // its version as the tool answers its version query: a tool
            // replaced by another release changes the operation (H1). Not
            // ctest's: the check of an operation calls no CTest before it
            // decides (Module 04 COL-03); ctest is bound by its digest
            let version = path.as_deref().filter(|_| role != "ctest").and_then(crate::collect::tool_version);
            json!({ "tool": role, "path": path.map(|p| p.display().to_string()), "sha256": sha256, "version": version })
        })
        .collect();
    let config = config.map(resolved_path).transpose()?;
    // the trace inputs the results' versions come from, by path and digest:
    // a case or procedure changed after approval runs nothing (Module 04 F1)
    let trace = match (&config, settings) {
        (Some(c), Some(s)) => json!(trace_inputs(c, s)),
        _ => Value::Null,
    };
    let v = json!({
        "schema": OPERATION_SCHEMA,
        "build": build.display().to_string(),
        "out": out.display().to_string(),
        "tests": names,
        "commands": commands,
        "registered": registered,
        "executable": { "path": exe.display().to_string(), "sha256": exe_sha },
        "tools": tools,
        "env": { "LLVM_BIN": std::env::var("LLVM_BIN").ok() },
        "llvm_bin": llvm_bin.map(|p| p.display().to_string()),
        "config": config.map(|p| p.display().to_string()),
        "settings": settings.map(sha),
        "trace": trace,
        // the analysis build a prepared coverage build names, by the bytes
        // of the file naming it: the run records it
        "coverage_of": std::fs::read(build.join(crate::prepare::MARKER)).ok().map(|b| sha(&b)),
    });
    let digest = format!("sha256:{}", crate::collect::sha256_hex(v.to_string().as_bytes()));
    Ok((v, digest))
}

/// The schema of an operation; `/2` binds the trace inputs (D-M4-8). A
/// digest of an earlier schema is never the operation of today's collect.
/// `/3` binds each tool's version and every compiler of the build
/// (Module 08 H1).
pub(crate) const OPERATION_SCHEMA: &str = "butterfly-operation/3";

/// Every file the trace configuration `settings` (the contents of the file
/// at `config`) reads records from, by its path relative to the
/// configuration's folder and its SHA-256, sorted. A file that cannot be
/// read, and a glob whose walk failed, are listed as such: never as empty.
pub(crate) fn trace_inputs(config: &Path, settings: &[u8]) -> Vec<Value> {
    let text = String::from_utf8_lossy(settings);
    let cfg = match butterfly_trace::config::parse(&text, config) {
        Ok(Some(c)) => c,
        Ok(None) => return Vec::new(),
        Err(e) => return vec![json!({ "error": e })],
    };
    let limits = butterfly_model::limits::Limits::from_env();
    let mut out: BTreeMap<String, Value> = BTreeMap::new();
    for group in &cfg.files {
        for g in &group.globs {
            match butterfly_trace::glob::expand(&cfg.root, g, &limits) {
                Ok(found) => {
                    for f in found {
                        let entry = match std::fs::read(cfg.root.join(&f.path)) {
                            Ok(b) => json!({ "path": f.path, "sha256": sha(&b) }),
                            Err(e) => json!({ "path": f.path, "unreadable": e.to_string() }),
                        };
                        out.insert(f.path.clone(), entry);
                    }
                }
                Err(e) => {
                    out.insert(format!("\u{0}{g}"), json!({ "glob": g, "error": e }));
                }
            }
        }
    }
    out.into_values().collect()
}

/// What a collection reads, as it is now, without running CTest: every
/// CTest registration file of `build` by digest, each program the tests
/// register by digest, the configuration's bytes by digest and the trace
/// inputs it names. Collect takes it when it starts and again before its
/// first CTest call, after the final listing and at close; what differs is
/// named by [`input_changes`] (Module 04 F1).
pub(crate) fn inputs_now(build: &Path, config: Option<&Path>) -> Value {
    let build = &std::fs::canonicalize(build).unwrap_or_else(|_| build.to_path_buf());
    let Registrations { files, tests, .. } = registrations(build);
    let registered: BTreeMap<String, Value> = files.iter().map(|(f, b)| (f.strip_prefix(build).unwrap_or(f).display().to_string(), json!(b.as_ref().map(|b| sha(b))))).collect();
    let programs: BTreeMap<String, Value> = tests
        .iter()
        .map(|t| {
            let p = std::fs::canonicalize(&t.program).unwrap_or_else(|_| t.program.clone());
            let digest = std::fs::read(&p).ok().map(|b| sha(&b));
            (p.display().to_string(), json!(digest))
        })
        .collect();
    let (settings, trace) = match config {
        Some(c) => match std::fs::read(c) {
            Ok(b) => (json!(sha(&b)), json!(trace_inputs(c, &b))),
            Err(e) => (json!(format!("unreadable: {e}")), Value::Null),
        },
        None => (Value::Null, Value::Null),
    };
    json!({ "registered": registered, "programs": programs, "settings": settings, "trace": trace })
}

/// What differs between two [`inputs_now`], each change named by its file.
pub(crate) fn input_changes(before: &Value, now: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let keyed = |v: &Value, k: &str| -> BTreeMap<String, Value> { v[k].as_object().map(|m| m.iter().map(|(a, b)| (a.clone(), b.clone())).collect()).unwrap_or_default() };
    for (key, what) in [("registered", "the CTest registration file"), ("programs", "the test executable")] {
        let (a, b) = (keyed(before, key), keyed(now, key));
        for (p, d) in &a {
            match b.get(p) {
                None => out.push(format!("{what} {p} was removed")),
                Some(e) if e != d => out.push(format!("{what} {p} changed")),
                _ => {}
            }
        }
        out.extend(b.keys().filter(|p| !a.contains_key(*p)).map(|p| format!("{what} {p} was added")));
    }
    if before["settings"] != now["settings"] {
        out.push("the configuration changed".to_string());
    }
    let traced = |v: &Value| -> BTreeMap<String, Value> {
        v["trace"].as_array().map(Vec::as_slice).unwrap_or_default().iter().map(|t| (t["path"].as_str().or(t["glob"].as_str()).unwrap_or("?").to_string(), t.clone())).collect()
    };
    let (a, b) = (traced(before), traced(now));
    for (p, d) in &a {
        match b.get(p) {
            None => out.push(format!("the trace record file {p} was removed")),
            Some(e) if e["unreadable"].is_string() || e["error"].is_string() => {
                out.push(format!("the trace record file {p} cannot be read ({})", e["unreadable"].as_str().or(e["error"].as_str()).unwrap_or_default()))
            }
            Some(e) if e != d => out.push(format!("the trace record file {p} changed")),
            _ => {}
        }
    }
    out.extend(b.keys().filter(|p| !a.contains_key(*p)).map(|p| format!("the trace record file {p} was added (matched now)")));
    out
}

/// What the build's CTest files say that is not read without running CTest
/// (an include, a variable): registrations whose command cannot be
/// confirmed (Module 04 A1, dynamic includes).
pub(crate) fn unmodelled(build: &Path) -> Vec<String> {
    registrations(build).unmodelled
}

/// How the operation `now` differs from the operation `approved`, a line
/// each, every tool by its role (Module 04 F1, check at close).
pub(crate) fn operation_changes(approved: &Value, now: &Value) -> Vec<String> {
    let short = |v: &Value| v.as_str().map(|h| h[..12.min(h.len())].to_string()).unwrap_or_else(|| "none".into());
    let tool = |v: &Value, role: &str| v["tools"].as_array().and_then(|t| t.iter().find(|t| t["tool"] == role)).cloned().unwrap_or(Value::Null);
    let roles: BTreeSet<String> = [approved, now].iter().flat_map(|v| v["tools"].as_array().into_iter().flatten().filter_map(|t| t["tool"].as_str().map(String::from))).collect();
    let mut out = Vec::new();
    for r in roles {
        let (a, b) = (tool(approved, &r), tool(now, &r));
        if a != b {
            out.push(format!(
                "the approved {r} {} (SHA-256 {}, {}) is now {} (SHA-256 {}, {})",
                a["path"],
                short(&a["sha256"]),
                a["version"].as_str().unwrap_or("no version"),
                b["path"],
                short(&b["sha256"]),
                b["version"].as_str().unwrap_or("no version")
            ));
        }
    }
    let keys: BTreeSet<&String> = [approved, now].iter().filter_map(|v| v.as_object()).flat_map(|o| o.keys()).collect();
    for k in keys.into_iter().filter(|k| k.as_str() != "tools") {
        if approved[k.as_str()] != now[k.as_str()] {
            out.push(format!("the approved operation's {k} is not what it is now"));
        }
    }
    out
}

/// [`operation`] as it is now, the settings read from the configuration
/// given.
pub(crate) fn operation_now(build: &Path, out: &Path, tests: &[String], config: Option<&Path>, llvm_bin: Option<&Path>) -> Result<(Value, String), String> {
    let settings = match config {
        Some(c) => Some(std::fs::read(c).map_err(|e| format!("the configuration {}: {e}", c.display()))?),
        None => None,
    };
    operation(build, out, tests, config, llvm_bin, settings.as_deref())
}

/// An operation in a line: what a refusal shows of it.
pub(crate) fn operation_summary(v: &Value) -> String {
    let tools: Vec<String> = v["tools"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|t| format!("{} {}", t["tool"].as_str().unwrap_or("?"), t["sha256"].as_str().map(|h| &h[..12.min(h.len())]).unwrap_or("not found")))
        .collect();
    let trace: Vec<String> = v["trace"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|t| match (t["path"].as_str(), t["sha256"].as_str()) {
            (Some(p), Some(h)) => format!("{p} {}", &h[..12.min(h.len())]),
            (Some(p), None) => format!("{p} unreadable"),
            _ => format!("{} {}", t["glob"].as_str().unwrap_or("?"), t["error"].as_str().unwrap_or("not read")),
        })
        .collect();
    format!(
        "tests {}; executable {} (SHA-256 {}); run folder {}; tools {}; settings {}; trace records {}",
        v["tests"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
        v["executable"]["path"].as_str().unwrap_or("?"),
        v["executable"]["sha256"].as_str().map(|h| &h[..12.min(h.len())]).unwrap_or("?"),
        v["out"].as_str().unwrap_or("?"),
        tools.join(", "),
        v["settings"].as_str().map(|h| format!("SHA-256 {}", &h[..12])).unwrap_or_else(|| "absent".into()),
        if trace.is_empty() { "none".to_string() } else { trace.join(", ") }
    )
}

/// The analysis build a coverage build was prepared from, when its marker
/// or its record of its steps is of another proof revision than this
/// version's (an earlier preparation).
fn earlier_preparation(cov: &Path) -> Option<PathBuf> {
    let read = |p: &Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let marker = read(&cov.join(crate::prepare::MARKER))?;
    let analysis = PathBuf::from(marker["analysis_build"].as_str()?);
    let current = |v: &Value| v["proof_revision"].as_u64() == Some(butterfly_ingest::equivalence::PROOF_REVISION);
    let steps = read(&cov.join(crate::prepare::STEPS));
    let fresh = marker["schema"] == "butterfly-coverage-build/2"
        && current(&marker)
        && steps.as_ref().is_some_and(|s| s["schema"] == butterfly_ingest::equivalence::STEPS_SCHEMA && current(s));
    (!fresh).then_some(analysis)
}

fn cache_value(cache: &str, key: &str) -> Option<String> {
    cache.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.split(':').next() == Some(key)).then(|| crate::prepare::unquote(v.trim()).to_string()).filter(|v| !v.is_empty())
    })
}

/// Whether `build` is a CMake build configured for the source root `root`.
fn configured_for(build: &Path, root: &Path) -> Option<Vec<u8>> {
    let cache = std::fs::read(build.join("CMakeCache.txt")).ok()?;
    let home = cache_value(&String::from_utf8_lossy(&cache), "CMAKE_HOME_DIRECTORY")?;
    (std::fs::canonicalize(home).ok()? == root).then_some(cache)
}

/// What a walk of the project found: builds configured for it, and YAML
/// files by the record container they hold.
#[derive(Default)]
struct Found {
    builds: Vec<PathBuf>,
    records: BTreeMap<&'static str, Vec<PathBuf>>,
}

/// Walk the project, without following a link or entering a hidden
/// folder, a build or a folder named in `skip`.
fn walk(root: &Path, skip: &[PathBuf]) -> Result<Found> {
    let mut found = Found::default();
    let mut todo = vec![(root.to_path_buf(), 0usize)];
    let mut entries = 0;
    while let Some((dir, depth)) = todo.pop() {
        if dir != root && configured_for(&dir, root).is_some() {
            found.builds.push(dir);
            continue;
        }
        if skip.contains(&dir) {
            continue;
        }
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for e in list.flatten() {
            entries += 1;
            if entries > MAX_ENTRIES {
                bail!("{} holds more than {MAX_ENTRIES} entries within {MAX_DEPTH} levels: name the build and records with --build and --requirements", root.display());
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(t) = e.file_type() else { continue };
            let p = e.path();
            if t.is_dir() && depth < MAX_DEPTH {
                todo.push((p, depth + 1));
            } else if t.is_file() && (name.ends_with(".yaml") || name.ends_with(".yml")) {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    for (key, group) in [("requirements:", "requirements"), ("test_cases:", "cases"), ("test_procedures:", "procedures")] {
                        if text.lines().any(|l| l.trim_end() == key || l.starts_with(&format!("{key} "))) {
                            found.records.entry(group).or_default().push(p.clone());
                        }
                    }
                }
            }
        }
    }
    found.builds.sort();
    for v in found.records.values_mut() {
        v.sort();
    }
    Ok(found)
}

/// Every path `butterfly collect` writes in its run folder (the layout in
/// collect.rs), for `executions` tests of the program `program`: each file
/// by its own name, since a folder that does not exist yet is taken by Git
/// for a file, which a rule like `out/` does not match (review of b83258b,
/// P2-05), and a negated rule can keep any one of them in view, in any one
/// execution (review of bff80da, P2).
fn run_paths(executions: usize, program: &str) -> Vec<String> {
    let mut v: Vec<String> = ["results.jsonl", "run-record.json", "coverage.json", "coverage.profdata"].map(String::from).to_vec();
    for i in 1..=executions.max(1) {
        for f in ["junit.xml", "ctest.log", "1.profraw", "coverage.profdata", "coverage.json"] {
            v.push(format!("executions/e{i}/{f}"));
        }
    }
    let b = format!("symbols/{program}.dSYM/Contents");
    v.extend([
        format!("{b}/Info.plist"),
        format!("{b}/Resources/DWARF/{program}"),
        format!("{b}/Resources/Relocations/aarch64/{program}.yml"),
        format!("{b}/Resources/Relocations/x86_64/{program}.yml"),
    ]);
    v
}

/// What Git says about a run folder `out` (reviews of bff80da, P2, and
/// 3530547).
#[derive(Debug)]
enum OutCheck {
    /// Not in a Git working copy: there is no checkout for it to dirty.
    Outside,
    /// Ignored as a whole folder, with every file collect names ignored:
    /// Git does not look inside an excluded folder, so no rule can bring
    /// back a file in it, whatever its name (profiles carry process ids).
    Ignored,
    /// Paths collect writes that Git would not ignore.
    InView(Vec<String>),
    /// Each file collect names is ignored, but by rules for what is in the
    /// folder, not the folder itself: a name init cannot predict could
    /// stay in view.
    NotWhole,
    /// Inside, or perhaps inside, a working copy Git could not be asked
    /// about: nothing is claimed, so the folder is not accepted.
    Unknown(String),
}

/// The ignore rule Git says decided a path: where it is written (source
/// and line) and its pattern (a negated one starts with `!`).
#[derive(Debug, Clone, PartialEq)]
struct Rule {
    at: String,
    pattern: String,
}

impl Rule {
    fn ignores(&self) -> bool {
        !self.pattern.starts_with('!')
    }
}

/// Git's answer for each path, by its own last matching rule: the
/// pattern, when one matched (a negated one starts with `!`). Git reads
/// the paths while its answers are read, so no number of paths can fill
/// both pipes and leave each side waiting for the other (review of
/// 3530547, P1).
fn check_ignore(root: &Path, paths: &[PathBuf]) -> Result<Vec<Option<Rule>>, String> {
    use std::io::Write as _;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["check-ignore", "--no-index", "--verbose", "--non-matching", "-z", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Git could not be run ({e})"))?;
    let mut input = Vec::new();
    for f in paths {
        input.extend_from_slice(f.as_os_str().as_encoded_bytes());
        input.push(0);
    }
    let stdin = child.stdin.take();
    // the writer closes Git's input when it is done, or when Git stops
    // reading; the answers are read meanwhile, and the child reaped
    let writer = std::thread::spawn(move || stdin.map(|mut i| i.write_all(&input)));
    let o = child.wait_with_output().map_err(|e| format!("Git's answer could not be read ({e})"))?;
    let sent = writer.join();
    if !matches!(o.status.code(), Some(0 | 1)) {
        return Err(format!("Git check-ignore failed: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("no message")));
    }
    if !matches!(sent, Ok(Some(Ok(())))) {
        return Err("the paths could not all be given to Git".into());
    }
    // four fields an answer: source, line, pattern, path, in the order asked
    let fields: Vec<&[u8]> = o.stdout.split(|b| *b == 0).collect();
    if fields.len() < paths.len() * 4 {
        return Err("Git answered for fewer paths than it was asked about".into());
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ok((0..paths.len())
        .map(|i| (!fields[i * 4].is_empty()).then(|| Rule { at: format!("{}:{}", text(fields[i * 4]), text(fields[i * 4 + 1])), pattern: text(fields[i * 4 + 2]) }))
        .collect())
}

/// Whether a run folder at `out` would leave the checkout clean. A folder
/// with no `.git` above it (and no GIT_DIR) is outside any checkout without
/// asking Git; otherwise an answer Git does not give is `Unknown`, never
/// "outside" (review of 3530547, P2).
fn out_check(root: &Path, out: &Path, executions: usize, program: &str) -> OutCheck {
    let near = out.ancestors().skip(1).find(|a| std::fs::symlink_metadata(a.join(".git")).is_ok()).map(Path::to_path_buf);
    let env = ["GIT_DIR", "GIT_WORK_TREE"].iter().any(|v| std::env::var_os(v).is_some());
    if near.is_none() && !env {
        return OutCheck::Outside;
    }
    let where_ = near.as_ref().map(|n| format!(" (a checkout at {})", n.display())).unwrap_or_default();
    let top = match Command::new("git").arg("-C").arg(root).args(["rev-parse", "--show-toplevel"]).output() {
        Err(e) => return OutCheck::Unknown(format!("Git could not be run ({e}) to ask whether the checkout{where_} ignores it")),
        Ok(o) if !o.status.success() => {
            let why = String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("no message").to_string();
            return OutCheck::Unknown(format!("Git could not find the checkout{where_}: {why}"));
        }
        Ok(o) => match std::fs::canonicalize(String::from_utf8_lossy(&o.stdout).trim()) {
            Ok(t) => t,
            Err(e) => return OutCheck::Unknown(format!("the checkout Git names cannot be resolved ({e})")),
        },
    };
    // the checkout nearest the folder must be the project's own: a
    // repository nested in it (ignored by the project, say) has rules of
    // its own and would be left unclean (review of 191dafb, P2)
    if let Some(n) = near.as_ref().and_then(|n| std::fs::canonicalize(n).ok()) {
        if out.starts_with(&top) && n != top {
            return OutCheck::Unknown(format!("it is in another checkout, at {}, nested in the project's, which init does not ask about", n.display()));
        }
    }
    if !out.starts_with(&top) {
        // outside the project's checkout, but with a `.git` above it: the
        // checkout of another repository, which it could dirty
        return match near {
            Some(n) => OutCheck::Unknown(format!("it is in another checkout, at {}, which init does not ask about", n.display())),
            None => OutCheck::Outside,
        };
    }
    // the folder and each folder above it in the checkout, by name; then
    // every path collect writes in it
    let mut bare: Vec<PathBuf> = out.ancestors().take_while(|a| *a != top).map(Path::to_path_buf).collect();
    bare.reverse();
    let files = run_paths(executions, program);
    let asked: Vec<PathBuf> = bare.iter().cloned().chain(files.iter().map(|f| out.join(f))).collect();
    let answers = match check_ignore(root, &asked) {
        Ok(a) => a,
        Err(e) => return OutCheck::Unknown(e),
    };
    let (dirs, inside) = answers.split_at(bare.len());
    let in_view: Vec<String> = files.iter().zip(inside).filter(|(_, a)| a.as_ref().is_none_or(|r| !r.ignores())).map(|(f, _)| f.clone()).collect();
    if !in_view.is_empty() {
        return OutCheck::InView(in_view);
    }
    // excluded as a folder: one rule decides every file in it, and that
    // rule is a folder-only one (`name/`, which only a folder above the
    // file can have matched), or the very rule that matches the folder, or
    // one above it, by name. A rule for the name that a later one gives
    // way to (`out`, `!out/`, `out/**`) is not enough: Git then looks
    // inside, and a name init cannot predict can be brought back (review
    // of 191dafb, P2)
    let first = inside.first().cloned().flatten();
    let one_rule = first.as_ref().filter(|r| r.ignores() && inside.iter().all(|a| a.as_ref() == Some(r)));
    let whole = one_rule.is_some_and(|r| r.pattern.ends_with('/') || dirs.iter().any(|d| d.as_ref() == Some(r)));
    if whole {
        OutCheck::Ignored
    } else {
        OutCheck::NotWhole
    }
}

/// A path as the file system will resolve it: its deepest existing folder
/// canonicalized, with the names below it kept as they are. `None` when a
/// `.` or `..` lies below that folder, where what it resolves to is not
/// known yet (review of bff80da, P1: `out` and `../out` are two folders).
fn resolved(p: &Path) -> Option<PathBuf> {
    let p = std::path::absolute(p).ok()?;
    for a in p.ancestors() {
        if let Ok(base) = std::fs::canonicalize(a) {
            let rest = p.strip_prefix(a).ok()?;
            if rest.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                return Some(base.join(rest));
            }
            return None;
        }
    }
    None
}

/// The project's sources as Git sees them: the commit, and every path
/// `git status` lists in the project with the digest of its bytes, so that
/// a source changed after the preview changes the plan and is named (case
/// A09.01). A project outside a checkout, or in one with no commit yet,
/// binds no revision: collect credits nothing of it in any case.
fn bind_source(p: &mut Plan, root: &Path) {
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(root).args(args).output().ok().filter(|o| o.status.success()).map(|o| o.stdout);
    let Some(head) = git(&["rev-parse", "--verify", "-q", "HEAD"]).map(|o| String::from_utf8_lossy(&o).trim().to_string()) else {
        return;
    };
    let Some(top) = git(&["rev-parse", "--show-toplevel"]).map(|o| PathBuf::from(String::from_utf8_lossy(&o).trim())) else {
        return;
    };
    let Some(status) = git(&["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all", "--", "."]) else {
        p.refused.push("git status cannot be read in the project: the sources the plan is for cannot be established".into());
        return;
    };
    p.seen.insert(Seen::Revision { head: head.clone() });
    let mut fields = status.split(|b| *b == 0).filter(|f| !f.is_empty());
    let mut n = 0;
    while let Some(f) = fields.next() {
        let f = String::from_utf8_lossy(f);
        let (code, path) = (f.get(..2).unwrap_or("").to_string(), f.get(3..).unwrap_or("").to_string());
        if code.contains('R') || code.contains('C') {
            // a rename or copy names where it came from next
            fields.next();
        }
        let sha256 = std::fs::symlink_metadata(top.join(&path)).ok().filter(|m| m.is_file()).and_then(|_| std::fs::read(top.join(&path)).ok()).map(|b| sha(&b));
        p.seen.insert(Seen::Change { path, status: code, sha256 });
        n += 1;
    }
    p.lines.push(format!(
        "source     commit {}{}",
        head.chars().take(12).collect::<String>(),
        if n == 0 { ", nothing changed since it".to_string() } else { format!(", and {n} path(s) changed since it (git status)") }
    ));
}

/// The sources the build compiles, and the project's headers they include,
/// each bound by its bytes whether Git tracks, ignores or has never seen
/// it (case A09.01; reviews of 0bc1acf and 5932207): read from the
/// `DependInfo.cmake` of every target CMake lists in
/// `CMakeFiles/TargetDirectories.txt` (its Makefile generators), nested
/// `add_subdirectory` targets included, and from the dependency files they
/// name, whose paths are relative to the top build folder. A compiled
/// object whose dependency file cannot be read leaves the inventory
/// incomplete: the plan names it and is refused, since a changed header
/// would go unseen. A build that lists no targets leaves the sources
/// unbound, and says so.
fn bind_compiled(p: &mut Plan, root: &Path, build: &Path) {
    let listed = std::fs::read_to_string(build.join("CMakeFiles/TargetDirectories.txt")).ok();
    let targets: Vec<PathBuf> = listed.iter().flat_map(|t| t.lines()).map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    let (mut sources, mut headers, mut incomplete) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    for target in &targets {
        // a target that compiles (CMake writes its flags.make) has its
        // record of what it compiled; a utility target has neither (review
        // of 702eb5e, P2)
        let Ok(info) = std::fs::read(target.join("DependInfo.cmake")) else {
            if target.join("flags.make").is_file() {
                incomplete.push(format!("{} is missing", shown(root, &target.join("DependInfo.cmake"))));
            }
            continue;
        };
        // the folder the target compiles in, for a relative header path
        let compiles_in = target.parent().and_then(Path::parent).unwrap_or(build);
        for (name, args) in cmake_commands(&String::from_utf8_lossy(&info)) {
            if name != "set" || args.first().map(String::as_str) != Some("CMAKE_DEPENDS_DEPENDENCY_FILES") {
                continue;
            }
            // source, object, compiler kind, dependency file
            for group in args[1..].chunks(4) {
                let Some(src) = group.first().filter(|s| !s.is_empty()) else { continue };
                sources.insert(PathBuf::from(src));
                let Some(dep) = group.get(3).filter(|d| !d.is_empty()) else { continue };
                let dep = build.join(dep);
                match std::fs::read_to_string(&dep) {
                    Ok(text) => {
                        let inputs: Vec<PathBuf> = depfile_inputs(&text).iter().filter_map(|h| std::fs::canonicalize(compiles_in.join(h)).ok()).collect();
                        // a listing that does not name its own source is
                        // empty or stale, not a source with no headers
                        let own = std::fs::canonicalize(src).ok();
                        if own.as_ref().is_none_or(|s| !inputs.contains(s)) {
                            incomplete.push(format!("{} does not list its source, {src}", shown(root, &dep)));
                        }
                        headers.extend(inputs.into_iter().filter(|c| c.starts_with(root)));
                    }
                    // an object never built has no dependency file yet;
                    // one built without it is an inventory with a hole
                    Err(e) if group.get(1).is_some_and(|o| build.join(o).is_file()) => incomplete.push(format!("{} cannot be read ({e})", shown(root, &dep))),
                    Err(_) => {}
                }
            }
        }
    }
    // checked first: a build whose only target lost its record lists no
    // sources, and is refused, not taken for one with none to bind (review
    // of dca5b00, P2)
    if !incomplete.is_empty() {
        p.refused.push(format!(
            "the build's record of what it compiled is incomplete, so the project headers its sources include cannot all be bound: {}. Build the project again (cmake --build) so CMake writes it, then run init again",
            incomplete.join(", ")
        ));
    }
    if sources.is_empty() {
        if incomplete.is_empty() {
            p.notes.push("the build lists no compiled sources init can read (no CMakeFiles/TargetDirectories.txt or DependInfo.cmake: another generator, or not built yet), so a source changed before approval is detected only when git status lists it".into());
        }
        return;
    }
    let sources: BTreeSet<PathBuf> = sources.into_iter().map(|s| std::fs::canonicalize(&s).unwrap_or(s)).collect();
    let headers: Vec<PathBuf> = headers.into_iter().filter(|h| !sources.contains(h)).collect();
    for f in sources.iter().chain(&headers) {
        p.seen.insert(match std::fs::read(f) {
            Ok(b) => Seen::File { path: shown(root, f), sha256: sha(&b) },
            Err(_) => Seen::Absent { path: shown(root, f) },
        });
    }
    p.lines.push(format!(
        "compiled   {} source(s) and {} header(s) of the project, each bound by its bytes{}",
        sources.len(),
        headers.len(),
        if incomplete.is_empty() { String::new() } else { format!(" (incomplete: {} dependency file(s) missing)", incomplete.len()) }
    ));
}

use butterfly_ingest::equivalence::depfile_inputs;

/// The tools collect will run for this build, found as collect finds them
/// ([`crate::collect::run_tools`]), each bound by the digest of its file
/// (case A09.02), the macOS symbol tools and the one chosen when a
/// fallback is included. A shared library they load is not bound.
fn bind_tools(p: &mut Plan, build: &Path, cache: &str) {
    for (role, path) in crate::collect::run_tools(cache, build, None) {
        let Some(path) = path else {
            p.notes.push(format!("no {role} was found for this build: collect will need one (for the LLVM tools, --llvm-bin or LLVM_BIN)"));
            p.seen.insert(Seen::Tool { role: role.into(), path: String::new(), sha256: String::new() });
            continue;
        };
        let sha256 = std::fs::read(&path).map(|b| sha(&b)).unwrap_or_default();
        p.lines.push(format!("tool       {role:<14} {} ({})", path.display(), if sha256.is_empty() { "cannot be read".to_string() } else { format!("SHA-256 {}", &sha256[..12]) }));
        p.seen.insert(Seen::Tool { role: role.into(), path: path.display().to_string(), sha256 });
    }
}

/// A run folder that can be used in place of `given`, which cannot: beside
/// the checkout the project is in, named after it, or beside `given` when
/// the project is in none; the first such name that is free and that
/// [`out_check`] finds outside the checkout or ignored as a whole. `None`
/// when there is none to offer.
fn replacement(root: &Path, given: &Path, tests: usize, program: &str) -> Option<PathBuf> {
    let top = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| std::fs::canonicalize(String::from_utf8_lossy(&o.stdout).trim()).ok());
    let (base, name) = match &top {
        Some(t) => (t.parent()?.to_path_buf(), format!("{}-out", t.file_name()?.to_string_lossy())),
        None => (std::fs::canonicalize(given.parent()?).ok()?, given.file_name()?.to_string_lossy().into_owned()),
    };
    (1..=20)
        .map(|k| base.join(if k == 1 && top.is_some() { name.clone() } else { format!("{name}-{k}") }))
        .filter(|c| std::fs::symlink_metadata(c).is_err())
        .find(|c| matches!(out_check(root, c, tests, program), OutCheck::Outside | OutCheck::Ignored))
}

/// Whether the checkout at `root` has a commit to be at.
fn has_commit(root: &Path) -> bool {
    Command::new("git").arg("-C").arg(root).args(["--no-optional-locks", "rev-parse", "--verify", "--quiet", "HEAD"]).output().is_ok_and(|o| o.status.success())
}

/// Whether `butterfly.toml` is untracked (or ignored) or differs from its
/// commit, classified as collect classifies it -- tracked first, so the
/// user's status display settings hide nothing (review of 4514887, P1-1).
/// `None` outside a Git checkout.
fn settings_uncommitted(root: &Path) -> Option<bool> {
    Command::new("git").arg("-C").arg(root).args(["--no-optional-locks", "rev-parse", "--is-inside-work-tree"]).output().ok().filter(|o| o.status.success())?;
    Some(!crate::collect::config_uncommitted(root, None).is_empty())
}

/// A path as the engineer gave it, resolved against the current directory
/// and with its links resolved, or why not.
fn resolve(p: &Path, what: &str) -> Result<PathBuf, String> {
    std::fs::canonicalize(p).map_err(|e| format!("{what} {}: {e}", p.display()))
}

/// A string as TOML writes it.
fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Read the project and decide, writing nothing.
fn plan(o: &Options) -> Result<Plan> {
    if let Some(lang) = &o.starter {
        return starter::plan(o, lang);
    }
    let root = std::fs::canonicalize(&o.root).with_context(|| format!("project root {}", o.root.display()))?;
    if !root.is_dir() {
        bail!("{} is not a directory", root.display());
    }
    let mut p = Plan { root: root.clone(), ..Default::default() };
    let starter_only: Vec<&str> = [
        ("--sample-tests", o.sample_tests),
        ("--sample-tags", o.sample_tags),
        ("--ignore-file", o.ignore_file),
        ("--generator", o.generator.is_some()),
        ("--runner", o.runner.is_some()),
    ]
    .into_iter()
    .filter(|(_, on)| *on)
    .map(|(f, _)| f)
    .collect();
    if !starter_only.is_empty() {
        p.refused.push(format!(
            "{}: these choose what a new project starts with, and need --starter c or --starter c++; init never adds them to a project that exists",
            starter_only.join(", ")
        ));
    }
    let held = HeldDir::open(&root).with_context(|| format!("opening {}", root.display()))?;
    let (dev, ino) = held.identity()?;
    p.seen.insert(Seen::Dir { path: ".".into(), dev, ino });
    p.lines.push(format!("project    {}", root.display()));
    // no verified configuration is defined in this version: none is
    // claimed, and no run earns qualification credit (BF-SETUP-016, -032;
    // Module 08 H4)
    p.lines.push("verified   none: this version defines no verified configuration, so a run earns no qualification credit".into());
    bind_source(&mut p, &root);

    // --- settings -----------------------------------------------------
    let settings_path = root.join("butterfly.toml");
    let settings = match held.entry(OsStr::new("butterfly.toml"))? {
        Entry::Absent => None,
        Entry::Other if held.has_file(OsStr::new("butterfly.toml")) => Some(held.read(OsStr::new("butterfly.toml")).context("reading butterfly.toml")?),
        other => bail!("{} is {other:?}, not a file: Butterfly reads its settings only from a regular file", settings_path.display()),
    };
    match &settings {
        Some(b) => {
            p.seen.insert(Seen::File { path: "butterfly.toml".into(), sha256: sha(b) });
        }
        None => {
            p.seen.insert(Seen::Absent { path: "butterfly.toml".into() });
        }
    }
    let settings_text = settings.as_ref().map(|b| String::from_utf8_lossy(b).into_owned());
    let parsed: Option<toml::Table> = match &settings_text {
        Some(t) => match t.parse::<toml::Table>() {
            Ok(t) => Some(t),
            Err(e) => {
                p.notes.push(format!("butterfly.toml is not valid TOML ({}): init proposes no change to it", e.message()));
                None
            }
        },
        None => None,
    };
    let existing_trace = match &settings_text {
        Some(t) => butterfly_trace::config::parse(t, &settings_path).map_err(|e| anyhow::anyhow!("{e}"))?,
        None => None,
    };
    let has_trace_key = parsed.as_ref().is_some_and(|t| t.contains_key("trace"));

    // --- builds and tests ---------------------------------------------
    let mut cfg = serde_json::Map::new();
    // the project it is for: an approval is of these choices for this
    // project, and does not carry to another (review of b83258b, P1-02)
    cfg.insert("root".into(), json!(root.display().to_string()));
    let skip: Vec<PathBuf> = o.out.iter().filter_map(|x| std::fs::canonicalize(x).ok()).collect();
    let found = walk(&root, &skip)?;
    let build = match &o.build {
        Some(b) => match resolve(b, "build directory") {
            Ok(b) if configured_for(&b, &root).is_some() => Some(b),
            Ok(b) => {
                p.refused.push(format!(
                    "--build {}: not a CMake build configured for {} (its CMakeCache.txt names another source directory, or there is none)",
                    b.display(),
                    root.display()
                ));
                None
            }
            Err(e) => {
                p.refused.push(e);
                None
            }
        },
        None => match found.builds.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            many => {
                p.unresolved.push(format!(
                    "build: {} CMake builds are configured for this project ({}); choose one with --build",
                    many.len(),
                    many.iter().map(|b| shown(&root, b)).collect::<Vec<_>>().join(", ")
                ));
                None
            }
        },
    };
    let mut target = None;
    let mut tests: Vec<Test> = Vec::new();
    let mut registered = 0;
    match &build {
        None if o.build.is_none() && found.builds.is_empty() => {
            p.notes.push("no configured CMake build of this project was found: coverage is not set up. Configure one (out of the source tree, or in an ignored folder), then run init again, or name it with --build".into());
        }
        None => {}
        Some(b) => {
            let cache = configured_for(b, &root).unwrap_or_default();
            p.seen.insert(Seen::File { path: format!("{}/CMakeCache.txt", shown(&root, b)), sha256: sha(&cache) });
            bind_tools(&mut p, b, &String::from_utf8_lossy(&cache));
            bind_compiled(&mut p, &root, b);
            let all = registered_tests(b, &mut p.seen, &root)?;
            registered = all.len();
            p.lines.push(format!("build      {} (CMake, {} registered test(s))", shown(&root, b), all.len()));
            let programs: BTreeSet<PathBuf> = all.iter().map(|t| t.program.clone()).collect();
            target = match &o.target {
                Some(t) => match resolve(t, "target") {
                    Ok(t) if programs.iter().any(|x| std::fs::canonicalize(x).ok().as_ref() == Some(&t)) => Some(t),
                    Ok(t) => {
                        p.refused.push(format!(
                            "--target {}: no test the build registers runs it ({})",
                            t.display(),
                            programs.iter().map(|x| shown(&root, x)).collect::<Vec<_>>().join(", ")
                        ));
                        None
                    }
                    Err(e) => {
                        p.refused.push(e);
                        None
                    }
                },
                None => match programs.len() {
                    0 => {
                        p.notes.push("the build registers no test (add_test): there is nothing for collect to run".into());
                        None
                    }
                    1 => std::fs::canonicalize(programs.iter().next().unwrap()).ok(),
                    _ => {
                        p.unresolved.push(format!(
                            "target: the tests run {} programs ({}); collect measures one executable per run: choose one with --target",
                            programs.len(),
                            programs.iter().map(|x| shown(&root, x)).collect::<Vec<_>>().join(", ")
                        ));
                        None
                    }
                },
            };
            if let Some(t) = &target {
                tests = all.into_iter().filter(|x| std::fs::canonicalize(&x.program).ok().as_ref() == Some(t)).collect();
                // the executable the tests run, as it is: another build at
                // the same path is another plan (A01, A09; review of 0bc1acf)
                match std::fs::read(t) {
                    Ok(b) => {
                        p.lines.push(format!("target     {} (SHA-256 {})", shown(&root, t), &sha(&b)[..12]));
                        p.seen.insert(Seen::File { path: shown(&root, t), sha256: sha(&b) });
                    }
                    Err(e) => {
                        p.refused.push(format!("the executable the tests run, {}, cannot be read ({e}): its bytes are what the plan binds", shown(&root, t)));
                        p.lines.push(format!("target     {}", shown(&root, t)));
                    }
                }
                for t in &tests {
                    p.lines.push(format!("  test     {}", t.name));
                }
            }
            cfg.insert("build".into(), json!(shown(&root, b)));
            cfg.insert("target".into(), json!(target.as_ref().map(|t| shown(&root, t))));
            cfg.insert("tests".into(), json!(tests.iter().map(|t| t.name.clone()).collect::<Vec<_>>()));
        }
    }

    // --- the run folder collect will write ---------------------------
    let mut out_rel = None;
    let mut out_abs: Option<PathBuf> = None;
    if let Some(out) = &o.out {
        let program = target.as_ref().and_then(|t| t.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "program".into());
        let given = std::path::absolute(out)?;
        // an existing, empty folder: the run goes in a fresh folder inside
        // it, named here and checked like any other (case A08.1); collect
        // still creates it, and never replaces anything
        let empty = std::fs::symlink_metadata(&given).is_ok_and(|m| m.is_dir()) && std::fs::read_dir(&given).is_ok_and(|mut d| d.next().is_none());
        let abs = if empty { given.join("run-1") } else { given.clone() };
        if empty {
            p.seen.insert(Seen::Absent { path: shown(&root, &abs) });
        }
        // in place of a folder that cannot be used: one that can, checked
        // as eligible, never made so by editing an ignore file (case A07.1)
        let instead = || match replacement(&root, &given, tests.len(), &program) {
            Some(r) => format!(" An eligible folder is {}: give --out {}", shown(&root, &r), sh_quote(&shown(&root, &r))),
            None => String::new(),
        };
        if !empty && std::fs::symlink_metadata(&abs).is_ok() {
            p.refused.push(format!("--out {}: it exists; collect writes a new run folder, and never replaces one: name a new one.{}", out.display(), instead()));
        } else {
            let parent = abs.parent().and_then(|x| std::fs::canonicalize(x).ok());
            match parent {
                None => p.refused.push(format!("--out {}: its parent folder does not exist", out.display())),
                Some(parent) => {
                    let abs = parent.join(abs.file_name().unwrap_or_default());
                    let advice =
                        format!("Name a folder outside the checkout, or one your ignore rules ignore as a whole, such as `out/` (init never edits ignore files).{}", instead());
                    match out_check(&root, &abs, tests.len(), &program) {
                        OutCheck::InView(v) => {
                            let more = if v.len() > 6 { format!(", and {} more", v.len() - 6) } else { String::new() };
                            p.refused.push(format!(
                                "--out {}: it is inside the Git working copy, and the ignore rules do not ignore everything collect writes there ({}{more}), so the run would leave the checkout unclean. {advice}",
                                out.display(),
                                v[..v.len().min(6)].join(", ")
                            ))
                        }
                        OutCheck::NotWhole => p.refused.push(format!(
                            "--out {}: it is inside the Git working copy, and the ignore rules ignore the files in it, not the folder itself, so a file whose name init cannot predict (each profile is named by its process id) could stay in view. {advice}",
                            out.display()
                        )),
                        OutCheck::Unknown(why) => p.refused.push(format!("--out {}: whether the run would leave the checkout clean cannot be checked: {why}. Name a folder outside the checkout", out.display())),
                        OutCheck::Outside | OutCheck::Ignored if empty => {
                            p.lines.push(format!("out        {} (a new run folder in the empty folder {}; collect creates it)", shown(&root, &abs), shown(&root, &given)));
                            out_rel = Some(shown(&root, &abs));
                            out_abs = Some(abs.clone());
                        }
                        OutCheck::Outside | OutCheck::Ignored => {
                            p.lines.push(format!("out        {} (collect creates it)", shown(&root, &abs)));
                            out_rel = Some(shown(&root, &abs));
                            out_abs = Some(abs.clone());
                        }
                    }
                }
            }
        }
        cfg.insert("out".into(), json!(out_rel));
    }

    // --- traceability -------------------------------------------------
    let mode = match (o.trace, &existing_trace) {
        (Some(m), _) => Some(m),
        (None, Some(_)) => None,
        (None, None) => {
            p.unresolved.push("trace: choose --trace use (name your record files), --trace templates (create commented templates for the missing families) or --trace skip".into());
            None
        }
    };
    cfg.insert(
        "trace".into(),
        json!(match mode {
            Some(TraceMode::Use) => "use",
            Some(TraceMode::Templates) => "templates",
            Some(TraceMode::Skip) => "skip",
            None => "existing",
        }),
    );
    if let Some(t) = &existing_trace {
        let groups: Vec<String> = t.files.iter().map(|g| format!("{} = {:?}", g.name, g.globs)).collect();
        p.lines.push(format!("trace      [trace] in butterfly.toml, level {:?}: kept as it is ({})", t.level, groups.join("; ")));
    }
    // the families the project already has, by their final file, their
    // template, or records the existing configuration reads
    let mut present: BTreeMap<Family, String> = BTreeMap::new();
    // the families records were found for elsewhere, by the record reader
    let mut discovered: BTreeMap<Family, BTreeSet<String>> = BTreeMap::new();
    if let Some(t) = &existing_trace {
        let set = butterfly_trace::records::load(t, butterfly_trace::model::Profile::Development);
        // what the mapping matched, and its bytes: the plan rests on them
        // (review of b83258b, P1-02)
        for m in &set.matched {
            for f in &m.files {
                match std::fs::read(root.join(f)) {
                    Ok(b) => p.seen.insert(Seen::File { path: f.clone(), sha256: sha(&b) }),
                    Err(_) => p.seen.insert(Seen::Absent { path: f.clone() }),
                };
            }
        }
        for f in FAMILIES {
            if let Some(r) = set.records.iter().find(|r| r.kind == Some(f.kind())) {
                present.insert(f, format!("records in {}", r.file));
            }
        }
    }
    if mode == Some(TraceMode::Templates) {
        // the YAML files that hold records and no mapping reads, read as
        // records (review of b83258b, P2-06; with a mapping too, review of
        // bff80da)
        let mapped: BTreeSet<String> = existing_trace
            .as_ref()
            .map(|t| butterfly_trace::records::load(t, butterfly_trace::model::Profile::Development).matched.into_iter().flat_map(|m| m.files).collect())
            .unwrap_or_default();
        let files: BTreeSet<String> = found.records.values().flatten().filter_map(|f| rel(&root, f)).filter(|r| !r.contains(['*', '?', '[', '{']) && !mapped.contains(r)).collect();
        if !files.is_empty() {
            let text = format!("[trace]\nlevel = \"C\"\n\n[trace.files]\nfound = [{}]\n", files.iter().map(|f| toml_str(f)).collect::<Vec<_>>().join(", "));
            if let Ok(Some(cfg)) = butterfly_trace::config::parse(&text, &settings_path) {
                let set = butterfly_trace::records::load(&cfg, butterfly_trace::model::Profile::Development);
                for f in &files {
                    if let Ok(b) = std::fs::read(root.join(f)) {
                        p.seen.insert(Seen::File { path: f.clone(), sha256: sha(&b) });
                    }
                }
                for r in &set.records {
                    if let Some(f) = FAMILIES.into_iter().find(|f| r.kind == Some(f.kind())) {
                        discovered.entry(f).or_default().insert(r.file.clone());
                    }
                }
            }
        }
    }
    let mut settings_append: Option<String> = None;
    match mode {
        Some(TraceMode::Skip) | None => {}
        Some(TraceMode::Use) => {
            // the record files: as given, else as found when unambiguous
            let given: [(&str, &Vec<PathBuf>); 3] = [("requirements", &o.requirements), ("cases", &o.cases), ("procedures", &o.procedures)];
            let mut files: BTreeMap<&str, Vec<String>> = BTreeMap::new();
            // with a [trace] section there, it is what is used: nothing is
            // looked for, and only files named are compared with it
            let named = given.iter().any(|(_, l)| !l.is_empty());
            for (group, list) in given {
                if existing_trace.is_some() && !named {
                    break;
                }
                let chosen: Vec<PathBuf> = if !list.is_empty() {
                    list.clone()
                } else {
                    let candidates = found.records.get(group).cloned().unwrap_or_default();
                    let dirs: BTreeSet<&Path> = candidates.iter().filter_map(|c| c.parent()).collect();
                    if dirs.len() > 1 {
                        p.unresolved.push(format!(
                            "{group}: record files in more than one folder ({}); name the ones to use with --{group}",
                            candidates.iter().map(|c| shown(&root, c)).collect::<Vec<_>>().join(", ")
                        ));
                        continue;
                    }
                    candidates
                };
                for f in chosen {
                    match resolve(&f, group) {
                        Ok(abs) => match rel(&root, &abs) {
                            Some(r) if butterfly_trace::glob::check(&r).is_ok() && !r.contains(['*', '?', '[', '{']) => match std::fs::read(&abs) {
                                Ok(b) => {
                                    p.seen.insert(Seen::File { path: r.clone(), sha256: sha(&b) });
                                    files.entry(group).or_default().push(r);
                                }
                                Err(e) => p.refused.push(format!("--{group} {}: {e}", f.display())),
                            },
                            Some(r) => p.refused.push(format!("--{group} {r}: a name with a glob character in it cannot be listed in [trace.files] as itself; rename it")),
                            None => p.refused.push(format!("--{group} {}: it is outside the project root, where butterfly.toml cannot name it", abs.display())),
                        },
                        Err(e) => p.refused.push(e),
                    }
                }
            }
            if existing_trace.is_none() && !files.contains_key("requirements") && !p.unresolved.iter().any(|u| u.starts_with("requirements")) {
                p.unresolved.push("requirements: no requirement records were found or named; name them with --requirements, or choose --trace templates or --trace skip".into());
            }
            let level = o.level.as_deref().map(str::to_ascii_uppercase);
            if existing_trace.is_none() && level.is_none() {
                p.unresolved.push("level: the software level the records are checked at; choose --level A, B, C or D".into());
            }
            cfg.insert("records".into(), json!(files));
            cfg.insert("level".into(), json!(level));
            if let Some(t) = &existing_trace {
                // never edited: shown, for the engineer to change by hand
                let wanted: BTreeMap<String, Vec<String>> = files.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
                let have: BTreeMap<String, Vec<String>> = t.files.iter().map(|g| (g.name.clone(), g.globs.clone())).collect();
                if !wanted.is_empty() && wanted != have {
                    p.notes.push(format!(
                        "butterfly.toml already has a [trace] section, which init never changes. To read these records instead, edit [trace.files] yourself:\n{}",
                        files_fragment(&files)
                    ));
                }
            } else if has_trace_key {
                p.notes.push("butterfly.toml holds a `trace` key that is not a [trace] section init can read: it proposes no change; add [trace] yourself".into());
            } else if p.unresolved.is_empty() && !files.is_empty() && settings_text.is_some() == parsed.is_some() {
                let base = format!("[trace]\nlevel = {}\n\n{}", toml_str(level.as_deref().unwrap_or("C")), files_fragment(&files));
                let mut section = base.clone();
                if let Some(out) = &out_rel {
                    section += &format!("\n# what `butterfly collect --out {out}` writes\n[trace.results]\ngeneric = [{}]\n", toml_str(&format!("{out}/results.jsonl")));
                    let probe = format!("{}\n{section}", settings_text.clone().unwrap_or_default());
                    if let Err(e) = butterfly_trace::config::parse(&probe, &settings_path) {
                        p.notes.push(format!("the trace cannot name the run's results where --out puts them ({e}); [trace.results] is left out, so its run obligations stay unchecked until you add it"));
                        section = base;
                    }
                }
                // checked with the real reader, as it will be read
                let before = settings_text.clone().unwrap_or_default();
                let sep = if before.is_empty() || before.ends_with("\n\n") {
                    ""
                } else if before.ends_with('\n') {
                    "\n"
                } else {
                    "\n\n"
                };
                let append = format!("{sep}{section}");
                let after = format!("{before}{append}");
                match butterfly_trace::config::parse(&after, &settings_path) {
                    Ok(Some(cfg)) => {
                        let set = butterfly_trace::records::load(&cfg, butterfly_trace::model::Profile::Development);
                        let bad: Vec<String> = set
                            .findings
                            .iter()
                            .filter(|f| f.severity == butterfly_trace::finding::Severity::Error && f.code.starts_with("TR-I"))
                            .map(|f| format!("{} {}{}: {}", f.code, f.file.as_deref().unwrap_or(""), f.id.as_ref().map(|i| format!(" {i}")).unwrap_or_default(), f.message))
                            .collect();
                        if bad.is_empty() {
                            let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
                            for r in &set.records {
                                *kinds.entry(r.kind.map_or("unresolved", kind_name)).or_default() += 1;
                            }
                            p.lines.push(format!("records    {}", kinds.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ")));
                            for f in set.findings.iter().filter(|f| !f.code.starts_with("TR-I")) {
                                p.notes.push(format!("the trace check will report {} {}: {}", f.code, f.id.as_deref().unwrap_or(""), f.message));
                            }
                            settings_append = Some(append);
                        } else {
                            p.refused.push(format!("the records are incomplete or malformed, so init proposes no [trace] section for them:\n  {}", bad.join("\n  ")));
                        }
                    }
                    Ok(None) => unreachable!("a [trace] section was written"),
                    Err(e) => p.refused.push(format!("the [trace] section init would write does not read back: {e}")),
                }
            }
        }
        Some(TraceMode::Templates) => {
            // which families, and where
            let mut chosen: BTreeMap<Family, String> = BTreeMap::new();
            let mut explicit: BTreeSet<Family> = BTreeSet::new();
            for t in &o.templates {
                let (name, dest) = match t.split_once('=') {
                    Some((n, d)) => (n, Some(d)),
                    None => (t.as_str(), None),
                };
                let Some(f) = Family::parse(name) else {
                    p.refused.push(format!("--template {t}: {name:?} is not one of system, high-level, low-level, cases, procedures"));
                    continue;
                };
                if dest.is_some() {
                    explicit.insert(f);
                }
                let dest = dest.unwrap_or(f.default_template());
                match destination(dest) {
                    Ok(d) if d.ends_with(".yaml.in") => {
                        if chosen.insert(f, d).is_some() {
                            p.refused.push(format!("--template {name}: given twice"));
                        }
                    }
                    Ok(d) => p.refused.push(format!("--template {name}={d}: a template's name ends in .yaml.in, which no record glob reads")),
                    Err(e) => p.refused.push(format!("--template {name}: {e}")),
                }
            }
            // a template that is there exactly as init writes it, and not yet
            // completed: the same setup again asks for nothing (case A04)
            let mut as_written = BTreeSet::new();
            for f in FAMILIES {
                let t = chosen.get(&f).cloned().unwrap_or_else(|| f.default_template().to_string());
                let fin = t.trim_end_matches(".in").to_string();
                for (path, what) in [(&fin, "its file"), (&t, "a template")] {
                    // a regular file of the project's own: a link is no
                    // record, and the walk refuses it as a destination
                    match std::fs::symlink_metadata(root.join(path)) {
                        Ok(m) if m.is_file() => {
                            if let Ok(b) = std::fs::read(root.join(path)) {
                                p.seen.insert(Seen::File { path: path.clone(), sha256: sha(&b) });
                                if path == &t && b == f.template(&fin).as_bytes() && !present.contains_key(&f) {
                                    as_written.insert(f);
                                }
                            }
                            present.entry(f).or_insert_with(|| format!("{what} {path} exists"));
                        }
                        Ok(_) => {}
                        Err(_) => {
                            p.seen.insert(Seen::Absent { path: path.clone() });
                        }
                    }
                }
            }
            for (f, why) in &present {
                if chosen.contains_key(f) && as_written.contains(f) {
                    p.lines.push(format!("template   {}: {why}, as init writes it; nothing to do", f.name()));
                } else if chosen.contains_key(f) {
                    p.refused.push(format!("--template {}: the project already has it ({why}); init offers templates only for missing families", f.name()));
                }
            }
            // records of a family found elsewhere: a template for it is a
            // choice the engineer makes by naming where it goes
            for (f, files) in &discovered {
                let list = files.iter().cloned().collect::<Vec<_>>().join(", ");
                if chosen.contains_key(f) && !present.contains_key(f) {
                    if explicit.contains(f) {
                        p.notes.push(format!("{} records are also in {list}; this template is in addition to them", f.name()));
                    } else {
                        p.refused.push(format!(
                            "--template {0}: {0} records are already in {list}. Select them with --trace use, or, if they are not this project's records, give --template {0}=PATH to create a template anyway",
                            f.name()
                        ));
                    }
                }
            }
            let missing: Vec<&str> = FAMILIES.iter().filter(|f| !present.contains_key(f) && !discovered.contains_key(f)).map(|f| f.name()).collect();
            if o.templates.is_empty() {
                let found: Vec<String> = discovered
                    .iter()
                    .filter(|(f, _)| !present.contains_key(f))
                    .map(|(f, files)| format!("{} in {}", f.name(), files.iter().cloned().collect::<Vec<_>>().join(", ")))
                    .collect();
                let found = if found.is_empty() { String::new() } else { format!("; records found: {}", found.join("; ")) };
                p.unresolved.push(if missing.is_empty() {
                    format!("template: every record family is already present; there is no template to offer (choose --trace skip or --trace use){found}")
                } else {
                    format!("template: choose the families to create templates for with --template FAMILY[=PATH] (missing: {}{found})", missing.join(", "))
                });
            }
            // a destination an active glob reads would be read as records
            if let Some(t) = &existing_trace {
                for (f, d) in &chosen {
                    for g in &t.files {
                        if let Some(glob) = g.globs.iter().find(|glob| butterfly_trace::glob::matches(glob, d)) {
                            p.refused.push(format!(
                                "--template {}: {d} is matched by [trace.files] {} = {glob:?}, which would read it as records; give it another place with --template {}=PATH, or leave it out",
                                f.name(),
                                g.name,
                                f.name()
                            ));
                        }
                    }
                }
            }
            let dests: Vec<(Family, String)> = chosen.into_iter().filter(|(f, _)| !present.contains_key(f)).collect();
            cfg.insert(
                "templates".into(),
                json!(dests
                    .iter()
                    .map(|(f, d)| json!({ "family": f.name(), "path": d, "revision": TEMPLATE_REVISION, "sha256": sha(f.template(d.trim_end_matches(".in")).as_bytes()) }))
                    .collect::<Vec<_>>()),
            );
            // the operations, each path checked on the way
            let run_folder = out_rel.as_deref().filter(|r| !r.starts_with("../") && *r != "..");
            let clashes = plan_clashes(&dests, run_folder);
            p.refused.extend(clashes.iter().cloned());
            let mut made: BTreeSet<String> = BTreeSet::new();
            for (f, d) in dests.iter().filter(|_| clashes.is_empty()) {
                match walk_destination(&held, d, &mut p.seen, &made) {
                    Ok(mkdirs) => {
                        for m in mkdirs {
                            if made.insert(m.clone()) {
                                p.ops.push(Op::Mkdir(m));
                            }
                        }
                        let fin = d.trim_end_matches(".in");
                        // the file it is to be completed as must be free
                        // (review of bff80da, P1)
                        if let Ok(m) = std::fs::symlink_metadata(root.join(fin)) {
                            let what = if m.is_dir() {
                                "a folder"
                            } else if m.file_type().is_symlink() {
                                "a symlink"
                            } else {
                                "something"
                            };
                            p.refused.push(format!("--template {}: {fin}, the file {d} is to be completed as, is already there as {what}", f.name()));
                            continue;
                        }
                        p.seen.insert(Seen::Absent { path: fin.to_string() });
                        p.ops.push(Op::Create { path: d.clone(), bytes: f.template(fin).into_bytes(), what: format!("{} template, inactive; complete it as {fin}", f.name()) });
                    }
                    Err(e) => p.refused.push(format!("--template {}: {e}", f.name())),
                }
            }
            if !dests.is_empty() {
                p.next.push("complete each template as its .yaml file, then: butterfly init --trace use (it checks the records before proposing them)".into());
            }
        }
    }
    // set when no collection is offered: nothing downstream of one is
    // offered either
    let mut collection_withheld = false;
    // butterfly.toml untracked or differing from its commit as the project
    // is now: a run collected from it is a diagnostic, and none is offered
    // without --diagnostic (F4, V01). A plan that writes the configuration
    // itself prints its commands for after the commit its note asks for
    // (Module 01): collect checks the configuration again, and a run of an
    // uncommitted one is a diagnostic that names it. Outside Git there is
    // nothing to commit it to, and in a repository with no commit yet no
    // run has a revision: either way every run is a diagnostic already, and
    // says why.
    let config_pending = settings_uncommitted(&root) == Some(true) && has_commit(&root);
    // why a collection of the build could only be a diagnostic, from its
    // toolchain (Module 08 H2, H3): none for a build init does not plan
    let toolchain_diag: Vec<String> = match &build {
        Some(b) => std::fs::read_to_string(b.join("CMakeCache.txt")).map(|c| crate::collect::toolchain_diagnostic(&c, b, None)).unwrap_or_default(),
        None => Vec::new(),
    };
    if let Some(append) = &settings_append {
        p.ops.push(Op::Settings { before: settings.as_ref().map(|b| sha(b)), append: append.clone() });
        cfg.insert("settings".into(), json!({ "action": if settings.is_some() { "append" } else { "create" }, "sha256": sha(append.as_bytes()) }));
        if settings_uncommitted(&root) == Some(true) || settings.is_none() {
            p.notes.push("butterfly.toml will differ from its commit: commit it before collecting, since a run of a checkout with changes is credited with nothing".into());
        }
    } else if settings_uncommitted(&root) == Some(true) {
        p.notes.push("butterfly.toml is untracked or differs from its commit: commit it before collecting, since a run of a checkout with changes is credited with nothing".into());
    }

    // --- what to run next, by hand -------------------------------------
    let trace_on = existing_trace.is_some() || p.ops.iter().any(|o| matches!(o, Op::Settings { .. }));
    // an analysis build, not built for coverage and not one Butterfly
    // prepared: its tests are collected from Butterfly's own coverage build
    // of it (Module 03), which init names and does not make
    // a coverage build prepared by an earlier check than this version's
    // proves nothing now: its analysis build is planned for a fresh
    // preparation, not a collection (review of the matrix r1, E5)
    let earlier = build.as_ref().and_then(|b| earlier_preparation(b));
    let analysis: Option<PathBuf> =
        earlier.clone().or_else(|| build.as_ref().filter(|b| target.as_ref().is_some_and(|t| !b.join(crate::prepare::MARKER).is_file() && !instrumented(b, t))).cloned());
    if let Some(b) = analysis.as_ref() {
        if let (Some(_), Some(cov)) = (&earlier, &build) {
            p.lines.push(format!(
                "coverage   {} was prepared by an earlier check than this version's (proof revision {}): its records prove nothing now, so Butterfly prepares its analysis build {} again",
                shown(&root, cov),
                butterfly_ingest::equivalence::PROOF_REVISION,
                shown(&root, b)
            ));
        }
        match crate::prepare::resolve(b, None) {
            Ok(r) => {
                p.lines.push(format!(
                    "coverage   {} is not built for coverage: Butterfly prepares its own coverage build of it in {} (its cache with only the coverage options and the compile-commands export added, seed SHA-256 {}), and the tests are collected there. Ingest transfers the coverage to this build only when it shows the two equivalent",
                    shown(&root, b),
                    r.cov.display(),
                    &r.seed_sha[..12]
                ));
                // bound to the settings this plan was made from (self-review
                // of dca5b00, P2-8)
                let argv = vec!["butterfly".to_string(), "prepare".into(), "--analysis-build".into(), shown(&root, b), "--seed".into(), format!("sha256:{}", r.seed_sha)];
                let shell = argv.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ");
                p.lines.push(format!("command    {shell}"));
                p.lines.push(format!("  in       {}", root.display()));
                p.commands.push(json!({ "argv": argv, "cwd": root.display().to_string(), "seed_sha256": r.seed_sha }));
                p.next.insert(0, shell);
                p.next
                    .insert(1, format!("butterfly init --build {} with the same choices: it plans the collection from the coverage build", sh_quote(&r.cov.display().to_string())));
            }
            // nothing is collected from it: a refusal, with what to do, not
            // "nothing to write" (self-review of dca5b00, P2-6)
            Err(why) => p.refused.push(format!("{} is not built for coverage, and Butterfly cannot prepare a coverage build of it: {why}", shown(&root, b))),
        }
    } else if let (Some(_), Some(_), false, false) = (&build, &target, toolchain_diag.is_empty(), o.diagnostic) {
        // a toolchain whose runs are diagnostic (Apple clang, a reader
        // missing from the governing directory): no collection offered
        // without --diagnostic, each reason named before collection
        // (Module 08 H2, H3; the Module 05 rule, D5)
        collection_withheld = true;
        for why in &toolchain_diag {
            p.notes.push(format!("no collection is offered: {why}. To collect it anyway, as a diagnostic run credited with nothing, run init again with --diagnostic"));
        }
        if config_pending {
            p.notes.push("butterfly.toml is uncommitted too: commit it as well before a collection can be credited".into());
        }
    } else if let (Some(_), Some(_), true, false) = (&build, &target, config_pending, o.diagnostic) {
        // an uncommitted configuration in a checkout with a commit: no
        // collection at all -- no command, operation or action to run, and
        // nothing downstream of a run not offered (F4, V01; review of
        // 4514887, P1-1)
        collection_withheld = true;
        p.notes.push(
            "no collection is offered while butterfly.toml is uncommitted: commit it, then run init again for a collection to plan. To collect now anyway, as a diagnostic run credited with nothing, run init again with --diagnostic"
                .into(),
        );
    } else if let (Some(b), Some(_)) = (&build, &target) {
        // the digest collect checks, printed on the ingest command too: the
        // run is ingested only as the operation approved (Module 04 F2)
        let mut approved: Option<String> = None;
        let mut argv: Vec<String> = vec!["butterfly".into(), "collect".into(), "--build".into(), shown(&root, b)];
        if let Some(o) = &out_rel {
            argv.extend(["--out".to_string(), o.clone()]);
        }
        if trace_on {
            argv.extend(["--config".to_string(), "butterfly.toml".to_string()]);
        }
        // the selected executable's tests, when the build has others: the
        // command runs exactly what the plan shows (review of b83258b, P2-04)
        if tests.len() < registered {
            for t in &tests {
                argv.extend(["--test".to_string(), t.name.clone()]);
            }
        }
        // a diagnostic run, approved with --diagnostic while butterfly.toml
        // is uncommitted: the command carries the decision, so it stays a
        // diagnostic whenever it runs, and it checks no operation (F4;
        // review of 4514887, P1-2)
        let diagnostic_only = config_pending || !toolchain_diag.is_empty();
        if diagnostic_only {
            argv.push("--diagnostic".into());
        }
        let mut shell = argv.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ");
        let c = if diagnostic_only {
            if config_pending {
                p.notes.push(
                    "the collection offered is a diagnostic run, approved with --diagnostic: butterfly.toml is uncommitted. Its command carries --diagnostic, so the run is credited with nothing even if butterfly.toml is committed before it runs; for a creditable run, commit butterfly.toml and run init again"
                        .into(),
                );
            }
            for why in &toolchain_diag {
                p.notes.push(format!("the collection offered is a diagnostic run, approved with --diagnostic: {why}"));
            }
            match &out_rel {
                Some(o) => {
                    let env = std::env::var("LLVM_BIN").ok();
                    p.lines.push("operation  none: a diagnostic run checks no planned operation and is credited with nothing".into());
                    p.lines.push(format!("command    {shell}"));
                    p.lines.push(format!("  in       {}", root.display()));
                    p.lines.push(format!(
                        "  env      {}",
                        match &env {
                            Some(v) => format!("LLVM_BIN={v}"),
                            None => "LLVM_BIN not set: collect uses the LLVM tools beside the compiler".into(),
                        }
                    ));
                    p.lines.push(format!("  creates  {o} (a new diagnostic run folder)"));
                    p.commands.push(json!({ "argv": argv, "cwd": root.display().to_string(), "env": { "LLVM_BIN": env }, "operation": null, "diagnostic": true }));
                    shell
                }
                None => format!("{shell} --out <a new, ignored folder>"),
            }
        } else {
            match &out_rel {
                // the command is part of the plan: its arguments, the folder it
                // runs in and the environment it reads are bound in the plan's
                // digest, and the run it creates records that digest (cases A01
                // and A24). Its run folder is a fresh path: nothing of what is
                // in it is hashed before collect creates it.
                Some(o) => {
                    let env = std::env::var("LLVM_BIN").ok();
                    // the collection itself, as it will be once this plan is
                    // applied: collect checks it before running anything, so a
                    // test registered, an executable rebuilt, a tool replaced or
                    // the settings changed after approval runs nothing under it
                    // (case A24; review of 0bc1acf)
                    let after = match (&settings_append, &settings) {
                        (Some(a), Some(b)) => Some([b.as_slice(), a.as_bytes()].concat()),
                        (Some(a), None) => Some(a.as_bytes().to_vec()),
                        (None, b) => b.clone(),
                    };
                    let selected: Vec<String> = if tests.len() < registered { tests.iter().map(|t| t.name.clone()).collect() } else { Vec::new() };
                    let config = trace_on.then(|| root.join("butterfly.toml"));
                    let unmodelled = registrations(b).unmodelled;
                    let op = match operation(b, &root.join(o), &selected, config.as_deref(), None, if trace_on { after.as_deref() } else { None }) {
                        // a collection init cannot describe without running
                        // CTest is offered as a manual one: no operation is
                        // checked, so none is claimed (review of 5932207)
                        Err(_) if !unmodelled.is_empty() => {
                            p.lines.push(format!(
                            "operation  none checked: the build's CTest files say what init does not read without running CTest ({}). The command below is a manual collection; its run records no setup operation or plan",
                            unmodelled.join("; ")
                        ));
                            None
                        }
                        Ok((_, digest)) => {
                            shell = format!("{shell} --operation {digest}");
                            approved = Some(digest.clone());
                            p.lines.push(format!("operation  {digest} (the collection below, checked by collect before it runs anything)"));
                            Some(digest)
                        }
                        Err(e) => {
                            p.refused.push(format!("the collection cannot be described for collect to check it: {e}"));
                            None
                        }
                    };
                    // a plan with nothing to write is never applied, so it
                    // names no plan: nothing approved the command
                    // a plan with nothing to write is never applied, so it
                    // names no plan: nothing approved the command; and a plan
                    // is named only beside the operation collect checks
                    p.lines.push(if p.ops.is_empty() || op.is_none() {
                        format!("command    {shell}")
                    } else {
                        format!("command    {shell} --plan <this plan's digest, once applied>")
                    });
                    p.lines.push(format!("  in       {}", root.display()));
                    p.lines.push(format!(
                        "  env      {}",
                        match &env {
                            Some(v) => format!("LLVM_BIN={v}"),
                            None => "LLVM_BIN not set: collect uses the LLVM tools beside the compiler".into(),
                        }
                    ));
                    p.lines.push(format!("  creates  {o} (a new run folder: its files are recorded, with their digests, when collect creates them)"));
                    let checked = op.is_some();
                    p.commands.push(json!({ "argv": argv, "cwd": root.display().to_string(), "env": { "LLVM_BIN": env }, "operation": op }));
                    if checked {
                        format!("{shell} --plan {PLAN_MARK}")
                    } else {
                        shell
                    }
                }
                None => format!("{shell} --out <a new, ignored folder>"),
            }
        };
        p.next.insert(0, c);
        p.next.insert(
            1,
            format!(
                "butterfly ingest --run {} -o evidence.json{}",
                out_rel.as_deref().map(sh_quote).unwrap_or_else(|| "<that folder>".into()),
                approved.map(|d| format!(" --operation {d}")).unwrap_or_default()
            ),
        );
    }
    if trace_on {
        // the results the trace reads are the ones the configuration names:
        // another run's would be credited instead of this one's (review of
        // b83258b, P1-01), so the trace is suggested only when they are this
        // run's, and otherwise the change to make is named
        let named: Vec<String> = match &existing_trace {
            Some(t) => t.results.generic.iter().cloned().chain(t.results.junit.iter().map(|j| j.report.clone())).collect(),
            None => out_rel
                .iter()
                .map(|o| format!("{o}/results.jsonl"))
                .filter(|_| p.ops.iter().any(|op| matches!(op, Op::Settings { append, .. } if append.contains("[trace.results]"))))
                .collect(),
        };
        let this = out_rel.as_ref().map(|o| format!("{o}/results.jsonl"));
        // compared as the file system will resolve them, the configuration's
        // names from the folder butterfly.toml is in: a name only, `out`
        // against `../out`, is two folders (review of bff80da, P1); a path
        // whose resolution is not known yet counts as another run's
        let this_resolved = out_abs.as_ref().and_then(|a| resolved(&a.join("results.jsonl")));
        let same = |n: &str| this_resolved.is_some() && resolved(&root.join(n)) == this_resolved;
        let stale = build.is_some() && !named.is_empty() && !named.iter().any(|n| same(n));
        if stale {
            let fix = match &this {
                Some(t) => format!("Change [trace.results] to generic = [{}], commit it, and only then trace with: butterfly trace check --evidence evidence.json", toml_str(t)),
                None => "Give --out the folder [trace.results] names, if it is new, or change [trace.results] to the new run's results.jsonl, before tracing".to_string(),
            };
            // a note, not a command: nothing printed to run would trace
            // the other run's outcomes
            p.notes.push(format!(
                "butterfly.toml's [trace.results] reads {}, which is not {}: a trace now would credit that run's outcomes instead of this run's. {fix} (init never edits an existing [trace] section)",
                named.join(", "),
                this.as_deref().unwrap_or("the run collect is about to write")
            ));
        } else if collection_withheld {
            // no run offered, so no evidence of one to trace
        } else {
            p.next.push(if build.is_some() {
                "butterfly trace check --evidence evidence.json".into()
            } else {
                "butterfly trace check   (records only: no evidence, so no measured reach)".into()
            });
        }
    }
    // the commands are written from the project root: from anywhere else,
    // go there first
    if !p.next.is_empty() && std::env::current_dir().ok().and_then(|c| std::fs::canonicalize(c).ok()).as_ref() != Some(&root) {
        p.next.insert(0, format!("cd {}", sh_quote(&root.display().to_string())));
    }
    p.config = json!({ "schema": SCHEMA, "choices": Value::Object(cfg) });
    Ok(p)
}

/// Planned paths that cannot all be made (reviews of b83258b, P1-03, and
/// bff80da, P1), checked against each other before anything is written.
/// Each owner -- a template family, or the run folder collect is to create
/// -- claims every folder on its way, which owners may share, and its own
/// names exclusively: the template and the file it is completed as, or the
/// run folder. Any other two claims on one name (or on two names that
/// differ only in case, one name on a case-insensitive volume) refuse the
/// plan, naming both owners.
fn plan_clashes(dests: &[(Family, String)], run_folder: Option<&str>) -> Vec<String> {
    let mut claims: Vec<(String, &str, String)> = Vec::new();
    let mut claim = |path: &str, own: Vec<(String, &'static str)>, owner: String| {
        let parts: Vec<&str> = path.split('/').collect();
        for k in 1..parts.len() {
            claims.push((parts[..k].join("/"), "a folder", owner.clone()));
        }
        for (name, kind) in own {
            claims.push((name, kind, owner.clone()));
        }
    };
    for (f, d) in dests {
        claim(d, vec![(d.clone(), "a template"), (d.trim_end_matches(".in").to_string(), "the file it is completed as")], format!("--template {}={d}", f.name()));
    }
    if let Some(r) = run_folder {
        claim(r, vec![(r.to_string(), "the run folder collect creates")], format!("--out {r}"));
    }
    let mut why = BTreeSet::new();
    for (i, (a, ka, oa)) in claims.iter().enumerate() {
        for (b, kb, ob) in &claims[i + 1..] {
            // owners share a folder only by its exact name
            if a.to_lowercase() != b.to_lowercase() || (a == b && *ka == "a folder" && *kb == "a folder") {
                continue;
            }
            why.insert(if a != b {
                format!("{a} (for {oa}) and {b} (for {ob}) differ only in case: one name on a case-insensitive volume")
            } else {
                format!("{a} is needed as {ka} for {oa} and as {kb} for {ob}")
            });
        }
    }
    why.into_iter().collect()
}

fn kind_name(k: butterfly_trace::model::Kind) -> &'static str {
    use butterfly_trace::model::Kind;
    match k {
        Kind::System => "system",
        Kind::HighLevel => "high-level",
        Kind::LowLevel => "low-level",
        Kind::TestCase => "test case(s)",
        Kind::TestProcedure => "test procedure(s)",
    }
}

fn files_fragment(files: &BTreeMap<&str, Vec<String>>) -> String {
    let mut s = String::from("[trace.files]\n");
    for (g, list) in files {
        s += &format!("{g} = [{}]\n", list.iter().map(|f| toml_str(f)).collect::<Vec<_>>().join(", "));
    }
    s
}

pub(crate) fn sh_quote(s: &str) -> String {
    if s.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Walk the folders of `dest` from the root without following a link:
/// the ones to make, in order, with what is there observed. Refuses a
/// link, a file where a folder is needed, anything at the name itself, and
/// a name that differs only in case from one already there.
fn walk_destination(root: &HeldDir, dest: &str, seen: &mut BTreeSet<Seen>, made: &BTreeSet<String>) -> Result<Vec<String>, String> {
    let parts: Vec<&str> = dest.split('/').collect();
    let mut dir: Option<HeldDir> = None;
    let mut mkdirs = Vec::new();
    let mut so_far = String::new();
    for (k, part) in parts.iter().enumerate() {
        let here = dir.as_ref().unwrap_or(root);
        let last = k + 1 == parts.len();
        if !so_far.is_empty() {
            so_far.push('/');
        }
        so_far.push_str(part);
        let name = OsStr::new(part);
        let names = if mkdirs.is_empty() { here.names().map_err(|e| format!("{so_far}: {e}"))? } else { Vec::new() };
        if let Some(alias) = names.iter().map(|n| n.to_string_lossy()).find(|n| n.to_lowercase() == part.to_lowercase() && n != part) {
            return Err(format!("{so_far}: {alias} is already there, the same name on a case-insensitive volume"));
        }
        if !mkdirs.is_empty() || made.contains(&so_far) {
            // inside a folder the plan makes: nothing is there yet
            if last {
                return Ok(mkdirs);
            }
            mkdirs.push(so_far.clone());
            continue;
        }
        match here.entry(name).map_err(|e| format!("{so_far}: {e}"))? {
            Entry::Absent => {
                seen.insert(Seen::Absent { path: so_far.clone() });
                if !last {
                    mkdirs.push(so_far.clone());
                }
            }
            Entry::Dir if !last => {
                let sub = here.subdir(name).map_err(|e| format!("{so_far}: {e}"))?;
                let (dev, ino) = sub.identity().map_err(|e| format!("{so_far}: {e}"))?;
                seen.insert(Seen::Dir { path: so_far.clone(), dev, ino });
                dir = Some(sub);
            }
            Entry::Symlink(t) => return Err(format!("{so_far} is a symlink (to {}): init writes only through folders of the project's own", t.display())),
            Entry::Dir => return Err(format!("{so_far} is a folder")),
            _ if last => return Err(format!("{so_far} already exists: init never replaces a file")),
            _ => return Err(format!("{so_far} is a file, where a folder is needed")),
        }
    }
    Ok(mkdirs)
}

fn print_plan(p: &Plan) {
    for l in &p.lines {
        eprintln!("{l}");
    }
    for o in &p.ops {
        match o {
            Op::Mkdir(d) => eprintln!("create     {d}/   (folder)"),
            Op::Create { path, bytes, what } => {
                eprintln!("create     {path}   ({what}; {} bytes, sha256 {})", bytes.len(), sha(bytes));
                for l in String::from_utf8_lossy(bytes).lines() {
                    eprintln!("           | {l}");
                }
            }
            Op::Settings { before, append } => {
                eprintln!("{}     butterfly.toml   (last, once everything else is in place)", if before.is_some() { "append" } else { "create" });
                for l in append.lines() {
                    eprintln!("           + {l}");
                }
            }
        }
    }
    for n in &p.notes {
        eprintln!("note       {n}");
    }
}

/// Apply the plan, read again just before, to the project.
fn apply(p: &Plan) -> Result<Vec<String>, (Vec<String>, String)> {
    let mut done = Vec::new();
    let root = HeldDir::open(&p.root).map_err(|e| (done.clone(), format!("{}: {e}", p.root.display())))?;
    let open_parent = |path: &str| -> std::io::Result<(HeldDir, String)> {
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().unwrap_or_default().to_string();
        let mut dir = HeldDir::open(&p.root)?;
        for part in parts {
            dir = dir.subdir(OsStr::new(part))?;
        }
        Ok((dir, name))
    };
    let exclusive = |done: &[String]| -> Result<(), String> {
        let Some(name) = &p.exclusive else { return Ok(()) };
        let ours: BTreeSet<&str> = done.iter().map(|d| d.trim_end_matches('/')).chain([name.as_str()]).collect();
        let now = starter::inventory(&p.root, name).map_err(|e| format!("{name}: {e}"))?;
        match now.iter().find(|x| !ours.contains(x.as_str())) {
            Some(x) => Err(format!("{x} appeared while the starter was being created; nothing is written beside what is not init's own")),
            None => Ok(()),
        }
    };
    for o in &p.ops {
        if let Err(e) = exclusive(&done) {
            return Err((done, e));
        }
        let r = match o {
            Op::Mkdir(d) => open_parent(d).and_then(|(dir, name)| dir.mkdir(OsStr::new(&name))).map(|_| format!("{d}/")),
            Op::Create { path, bytes, .. } => open_parent(path).and_then(|(dir, name)| dir.create_new(OsStr::new(&name), bytes)).map(|_| path.clone()),
            Op::Settings { before, append } => {
                let name = OsStr::new("butterfly.toml");
                match before {
                    None => root.create_new(name, append.as_bytes()).map(|_| "butterfly.toml".into()),
                    Some(want) => match root.read(name) {
                        Ok(now) if &sha(&now) == want => {
                            let mut after = now;
                            after.extend_from_slice(append.as_bytes());
                            root.publish(name, &after).map(|_| "butterfly.toml".into())
                        }
                        Ok(_) => Err(std::io::Error::other("it changed after the plan read it")),
                        Err(e) => Err(e),
                    },
                }
            }
        };
        match r {
            Ok(d) => done.push(d),
            Err(e) => {
                let what = match o {
                    Op::Mkdir(d) => format!("{d}/"),
                    Op::Create { path, .. } => path.clone(),
                    Op::Settings { .. } => "butterfly.toml".into(),
                };
                return Err((done, format!("{what}: {e}")));
            }
        }
    }
    Ok(done)
}

/// `butterfly init`. Returns the exit status: 0 done, previewed or nothing
/// to do; 2 a choice unresolved, refused or unapproved, or the project
/// changed, with nothing written; 3 stopped part-way, with what was done
/// listed.
pub fn run(o: &Options) -> Result<i32> {
    use std::io::{BufRead, IsTerminal, Write};
    let first = plan(o)?;
    print_plan(&first);
    if !first.refused.is_empty() || !first.unresolved.is_empty() {
        for r in &first.refused {
            eprintln!("refused    {r}");
        }
        for u in &first.unresolved {
            eprintln!("choose     {u}");
        }
        eprintln!("nothing was written");
        return Ok(2);
    }
    // the plan a command was printed by is named only once that plan was
    // applied: a preview or a plan with nothing to write approved nothing
    // (review of 0bc1acf)
    let next = |p: &Plan, applied: bool| {
        let digest = p.digest();
        for n in &p.next {
            let n = if applied { n.replace(PLAN_MARK, &digest) } else { n.replace(&format!(" --plan {PLAN_MARK}"), "") };
            eprintln!("next       {n}");
        }
    };
    if first.ops.is_empty() {
        eprintln!("nothing to write: the project already has what these choices need");
        next(&first, false);
        return Ok(0);
    }
    eprintln!("configuration {}", first.config_digest());
    eprintln!("plan          {}", first.digest());
    if o.preview {
        eprintln!("preview: nothing was written");
        next(&first, false);
        return Ok(0);
    }
    // approval: the configuration digest in full, or the engineer in the
    // terminal that started init
    match &o.approve_config {
        Some(given) if given == &first.config_digest() => {}
        Some(given) => {
            eprintln!("refused    --approve-config {given} is not this configuration's digest ({}): nothing was written", first.config_digest());
            return Ok(2);
        }
        None if o.non_interactive || !std::io::stdin().is_terminal() => {
            eprintln!("refused    no approval: give --approve-config {} to apply this configuration without a terminal; nothing was written", first.config_digest());
            return Ok(2);
        }
        None => {
            eprint!("apply this plan ({})? type yes to apply: ", first.digest());
            let _ = std::io::stderr().flush();
            let mut answer = String::new();
            let read = std::io::stdin().lock().read_line(&mut answer).unwrap_or(0);
            if read == 0 {
                eprintln!("\nno answer: nothing was written");
                return Ok(2);
            }
            if answer.trim() != "yes" {
                eprintln!("not applied: nothing was written");
                return Ok(0);
            }
        }
    }
    // read everything again: what is applied is what was approved
    let second = plan(o)?;
    if second.digest() != first.digest() || !second.refused.is_empty() || !second.unresolved.is_empty() {
        for c in changed_inputs(&first.seen, &second.seen) {
            eprintln!("changed    {c}");
        }
        for r in second.refused.iter().chain(&second.unresolved) {
            eprintln!("changed    {r}");
        }
        eprintln!("refused    the project changed since the plan was made: nothing was written and nothing approved stands. Run init again: it reads everything afresh and shows a new plan to approve");
        return Ok(2);
    }
    match apply(&second) {
        Ok(done) => {
            for d in &done {
                eprintln!("created    {d}");
            }
            eprintln!("applied    {}", second.digest());
            next(&second, true);
            Ok(0)
        }
        Err((done, why)) => {
            for d in &done {
                eprintln!("created    {d}");
            }
            eprintln!("stopped    {why}");
            let rest: Vec<String> = second
                .ops
                .iter()
                .map(|o| match o {
                    Op::Mkdir(d) => format!("{d}/"),
                    Op::Create { path, .. } => path.clone(),
                    Op::Settings { .. } => "butterfly.toml".into(),
                })
                .filter(|x| !done.contains(x))
                .collect();
            for r in &rest {
                eprintln!("not done   {r}");
            }
            match &second.exclusive {
                Some(name) => eprintln!("nothing was removed: {name} holds what is listed as created, and whatever appeared there; init never removes anything, so remove what you do not want, and create the starter in a new folder"),
                None => eprintln!(
                    "nothing was removed, and butterfly.toml was {}; run init again: it proposes only what is missing",
                    if done.iter().any(|d| d == "butterfly.toml") { "written" } else { "left as it was" }
                ),
            }
            Ok(3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctest_files_are_read_as_cmake_writes_them() {
        let text = "# CMake generated Testfile for \n# Source directory: /p\n\
            add_test([=[accepts valid]=] \"/b/sensor app\" \"nominal\")\n\
            set_tests_properties([=[accepts valid]=] PROPERTIES  _BACKTRACE_TRIPLES \"/p/CMakeLists.txt;10;add_test;/p/CMakeLists.txt;0;\")\n\
            add_test(plain /b/tool \"a\\\"b\")\n\
            subdirs(\"sub dir\")\n\
            #[[ a bracket comment add_test(no /x) ]]\n";
        let c = cmake_commands(text);
        let tests: Vec<_> = c.iter().filter(|(n, _)| n == "add_test").collect();
        assert_eq!(tests.len(), 2, "{c:?}");
        assert_eq!(tests[0].1[..3], ["accepts valid", "/b/sensor app", "nominal"]);
        assert_eq!(tests[1].1, ["plain", "/b/tool", "a\"b"]);
        assert!(c.iter().any(|(n, a)| n == "subdirs" && a == &["sub dir"]));
    }

    #[test]
    fn a_path_beside_the_root_is_named_from_it() {
        let r = Path::new("/w/proj");
        assert_eq!(shown(r, Path::new("/w/proj/build")), "build");
        assert_eq!(shown(r, Path::new("/w/proj")), ".");
        assert_eq!(shown(r, Path::new("/w/build dir/x")), "../build dir/x");
        assert_eq!(shown(r, Path::new("/elsewhere/x")), "/elsewhere/x");
    }

    #[test]
    fn a_destination_stays_inside_the_root() {
        assert_eq!(destination("a/b.yaml.in").unwrap(), "a/b.yaml.in");
        for bad in ["", "/abs/x.yaml.in", "../x.yaml.in", "a/../../x.yaml.in", "./a.yaml.in"] {
            assert!(destination(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_plan_rests_on_the_records_an_existing_mapping_reads() {
        // review of b83258b, P1-02: a record changed while the prompt was
        // open, its family unchanged, must change the plan
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir(root.join("spec")).unwrap();
        std::fs::write(root.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"spec/*.yaml\"]\n").unwrap();
        let sys = |text: &str| {
            std::fs::write(root.join("spec/system.yaml"), format!("requirements:\n  - id: SYS-1\n    type: system\n    status: proposed\n    text: {text}\n")).unwrap()
        };
        sys("The system shall work.");
        let o = Options { root: root.to_path_buf(), trace: Some(TraceMode::Templates), templates: vec!["cases".into()], ..Default::default() };
        let first = plan(&o).unwrap();
        assert!(first.refused.is_empty() && first.unresolved.is_empty(), "{:?} {:?}", first.refused, first.unresolved);
        sys("The system shall work well.");
        let second = plan(&o).unwrap();
        assert_eq!(first.config_digest(), second.config_digest(), "the same choices");
        assert_ne!(first.digest(), second.digest(), "but not the same plan");
        std::fs::write(root.join("spec/more.yaml"), "requirements: []\n").unwrap();
        assert_ne!(second.digest(), plan(&o).unwrap().digest(), "nor when the mapping matches another file");
    }

    #[test]
    fn a_template_holds_no_record() {
        for f in FAMILIES {
            let t = f.template("x.yaml");
            assert!(t.lines().all(|l| l.starts_with('#')), "{}: every line a comment", f.name());
            assert!(t.contains(TEMPLATE_REVISION));
        }
    }
}
