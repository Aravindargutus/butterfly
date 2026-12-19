// SPDX-License-Identifier: MIT OR Apache-2.0
//! BF-MONARCH-002. A trusted builder's statement about a fresh, isolated
//! build. A digest identifies an artifact. It cannot date its compilation.
use crate::{monarch::is_sha256, revision::Vcs, Provenance};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildRecord {
    pub schema: String,
    pub revision: String,
    pub policy: String,
    pub builder: String,
    pub system: String,
    pub language: String,
    pub compiler: String,
    pub compiler_sha256: String,
    pub target: String,
    pub command: Vec<String>,
    pub executable: String,
    pub objects: Vec<String>,
    pub dwarf: Vec<String>,
    pub build_info: String,
    // An aggregate export is a separate builder output. In profile mode
    // ingest produces the export itself from the checked executable.
    pub coverage: Option<String>,
    pub origins: Option<String>,
}

/// The first line `clang --version` prints, as upstream LLVM and the
/// distributions that repackage it spell it. Ubuntu's apt clang (the CI
/// runner's) names itself `Ubuntu clang version 18.1.3 (1ubuntu1)`.
const CLANG_VERSION_PREFIXES: [&str; 5] = ["clang version ", "Homebrew clang version ", "Apple clang version ", "Debian clang version ", "Ubuntu clang version "];

fn is_clang(compiler: &str) -> bool {
    CLANG_VERSION_PREFIXES.iter().any(|p| compiler.starts_with(p))
}

impl BuildRecord {
    pub fn canonical(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("build record only contains strings, arrays and options")
    }
}

impl Provenance {
    /// Validate from saved inputs too, before trusting any stored verdict.
    pub fn check_build_record(&self) -> Result<(), String> {
        let hashes = |role: &str| self.inputs.iter().filter(|i| i.role == role).map(|i| i.sha256.as_str()).collect::<Vec<_>>();
        let records = hashes("build-record");
        let Some(b) = self.build_record.as_ref() else {
            return if records.is_empty() { Ok(()) } else { Err("missing build record".into()) };
        };
        if records != [format!("{:x}", Sha256::digest(b.canonical()))] {
            return Err("build record disagrees with provenance".into());
        }
        let git = self.source_revision.as_ref().filter(|r| r.vcs == Vcs::Git).and_then(|r| r.id.as_ref());
        if git.is_none_or(|id| id.revision != b.revision) || !matches!(b.revision.len(), 40 | 64) || !b.revision.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("build record does not name this exact Git revision. Rebuild from the selected commit".into());
        }
        let supported = match (b.language.as_str(), b.system.as_str()) {
            ("c", "make" | "cmake") | ("c++", "cmake") => is_clang(&b.compiler),
            ("rust", "cargo") => b
                .compiler
                .strip_prefix("rustc ")
                .and_then(|s| s.split_whitespace().next())
                .is_some_and(|v| v.split('.').count() == 3 && v.split('.').all(|n| n.parse::<u32>().is_ok())),
            _ => false,
        };
        let agrees = |key: &str, expected: &str| self.build_info.get(key).is_none_or(|s| s == expected);
        if !agrees("compiler", &b.compiler) || !agrees("compiler_instr", &b.compiler) || !agrees("target", &b.target) || !agrees("build_system", &b.system) {
            return Err("compiler, target or build system conflicts with the controlled build record".into());
        }
        if !["flags_instr", "flags_target"].iter().all(|key| self.build_info.get(*key).is_some_and(|s| !s.trim().is_empty())) {
            return Err("build record requires effective flags_instr and flags_target".into());
        }
        // An explicit but invalid record is a refusal. Give the producer
        // the first inconsistent field so it can regenerate the right input.
        for (field, valid) in [
            ("schema", b.schema == "butterfly-build/1"),
            ("policy", b.policy == "clean-snapshot/1"),
            ("compiler, language or system", supported),
            ("builder", !b.builder.trim().is_empty()),
            ("target", !b.target.trim().is_empty()),
            ("compiler_sha256", is_sha256(&b.compiler_sha256)),
            ("command", b.command.first().is_some_and(|s| !s.trim().is_empty())),
            ("executable", is_sha256(&b.executable)),
            ("objects", !b.objects.is_empty() && b.objects == hashes("object")),
            ("dwarf", b.dwarf == hashes("dwarf")),
            ("build_info", hashes("build-info") == [&b.build_info]),
            ("origins", hashes("source-origins") == b.origins.iter().collect::<Vec<_>>()),
        ] {
            if !valid {
                return Err(format!("invalid or inconsistent build record field {field}. Rebuild with a controlled Clang Make/CMake or stable Rust Cargo build"));
            }
        }
        let binary = hashes("coverage-binary");
        if binary.is_empty() {
            if !b.objects.contains(&b.executable) || b.coverage.is_none() || hashes("coverage-json") != b.coverage.iter().collect::<Vec<_>>() {
                return Err("build record does not bind the analysed executable and aggregate coverage export".into());
            }
        } else if binary != [&b.executable] || b.coverage.is_some() {
            return Err("build record does not bind the instrumented executable for this profile run".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::is_clang;

    #[test]
    fn every_packaged_clang_names_a_controlled_compiler() {
        for name in [
            "clang version 23.1.7",
            "Homebrew clang version 23.1.7",
            "Apple clang version 17.0.0 (clang-1700.6.3.2)",
            "Debian clang version 18.1.8 (++20240731024944+3b5b5c1ec4a3-1~exp1~20240731145000.144)",
            "Ubuntu clang version 18.1.3 (1ubuntu1)",
        ] {
            assert!(is_clang(name), "{name}");
        }
    }

    #[test]
    fn another_compiler_or_a_bare_word_is_not_clang() {
        for name in ["gcc (Ubuntu 13.3.0-6ubuntu2~24.04) 13.3.0", "Ubuntu clang", "clang", "my clang version 1", ""] {
            assert!(!is_clang(name), "{name}");
        }
    }
}
