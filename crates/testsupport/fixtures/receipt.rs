// SPDX-License-Identifier: MIT OR Apache-2.0
//! Simulated CI receipt for the synthetic Monarch and adapter fixtures only.
//! No test helper is linked into either product binary.
use butterfly_model::{build_record::BuildRecord, InputArtifact, Provenance};
use sha2::{Digest, Sha256};
use std::path::Path;

fn digest(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}

fn record(revision: &str, object: String, dwarf: Vec<String>, info: String, coverage: Option<String>) -> BuildRecord {
    BuildRecord {
        schema: "butterfly-build/1".into(),
        policy: "clean-snapshot/1".into(),
        revision: revision.into(),
        builder: "test fixture".into(),
        system: "make".into(),
        language: "c".into(),
        compiler: "clang version 23.1.7".into(),
        compiler_sha256: digest(b"fixture compiler"),
        target: "test-host".into(),
        command: vec!["make".into()],
        executable: object.clone(),
        objects: vec![object],
        dwarf,
        build_info: info,
        coverage,
        origins: None,
    }
}

#[allow(dead_code)]
pub fn fixture(p: &mut Provenance) {
    let find = |role: &str| p.inputs.iter().filter(|i| i.role == role).map(|i| i.sha256.clone()).collect::<Vec<_>>();
    let obj = find("object")[0].clone();
    let mut b =
        record(&p.source_revision.as_ref().unwrap().id.as_ref().unwrap().revision, obj, find("dwarf"), find("build-info")[0].clone(), Some(find("coverage-json")[0].clone()));
    p.build_info.entry("flags_instr".into()).or_insert_with(|| "-fcoverage-mapping".into());
    p.build_info.entry("flags_target".into()).or_insert_with(|| "-g".into());
    p.build_info.insert("build_system".into(), "make".into());
    if let Some(c) = p.build_info.get("compiler") {
        b.compiler = c.clone();
    }
    if let Some(t) = p.build_info.get("target") {
        b.target = t.clone();
    }
    if let Some(exe) = find("coverage-binary").first() {
        b.executable = exe.clone();
        b.coverage = None;
    }
    p.inputs.retain(|i| i.role != "build-record");
    let raw = b.canonical();
    p.inputs.push(InputArtifact { role: "build-record".into(), path: "fixture.json".into(), sha256: digest(&raw), bytes: raw.len() as u64 });
    p.build_record = Some(b);
}

#[allow(dead_code)]
pub fn cli(root: &Path, build: &Path, dir: &Path, profiles: bool) -> std::path::PathBuf {
    let hash = |name: &str| digest(&std::fs::read(build.join(name)).unwrap());
    let rev = std::process::Command::new("git").current_dir(root).args(["rev-parse", "HEAD"]).output().unwrap();
    let companion = "app.dSYM/Contents/Resources/DWARF/app";
    let dwarf = build.join(companion).is_file().then(|| hash(companion)).into_iter().collect();
    let mut r = record(String::from_utf8(rev.stdout).unwrap().trim(), hash("app"), dwarf, hash("build-info.txt"), (!profiles).then(|| hash("coverage.json")));
    if profiles {
        r.executable = hash("tests-instr");
    }
    let info = std::fs::read_to_string(build.join("build-info.txt")).unwrap().replace("build_system=shell", "build_system=make");
    std::fs::write(dir.join("fixture-info.txt"), &info).unwrap();
    r.build_info = digest(info.as_bytes());
    for line in info.lines() {
        if let Some(s) = line.strip_prefix("compiler=") {
            r.compiler = s.into();
        }
        if let Some(s) = line.strip_prefix("target=") {
            r.target = s.into();
        }
    }
    let path = dir.join("fixture-receipt.json");
    std::fs::write(&path, r.canonical()).unwrap();
    path
}
