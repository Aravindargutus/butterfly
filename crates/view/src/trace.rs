// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The trace page's data (T3): a trace sidecar, shown only while it is
//! current.
//!
//! The viewer is given a sidecar by path, as every consumer is (trace design
//! §9.1), with the `[trace]` configuration, the profile and the variant it
//! is to be checked against: nothing the sidecar records chooses any of
//! them. Each time the page asks, the sidecar and the configuration are
//! read again and [`butterfly_trace::sidecar::currency`] runs against the
//! evidence this server is showing -- the check `trace export` runs before
//! it writes anything. A current sidecar's answer is the check run afresh
//! and its view; a stale one's is the reasons, and no number or verdict at
//! all (§9.3).

use butterfly_trace::model::Profile;
use butterfly_trace::sidecar;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// `serve --trace` and its companions.
#[derive(Debug, Clone)]
pub struct TraceOptions {
    /// The sidecar, from `trace build`.
    pub sidecar: PathBuf,
    /// The butterfly.toml holding the `[trace]` section it is checked
    /// against.
    pub config: PathBuf,
    /// The profile it is checked under; `None` for the configuration's
    /// `default_profile`.
    pub profile: Option<String>,
    /// The variant the evidence stands for, compared with the one the
    /// sidecar was built for. With several evidence files it also names the
    /// one the trace is about.
    pub variant: Option<String>,
    /// This Butterfly, as a sidecar names the tool that built it.
    pub tool: String,
}

/// The trace, as the server holds it: its options, the profile they name,
/// and the variant it is checked against, by position.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    pub opts: TraceOptions,
    pub profile: Option<Profile>,
    pub served: usize,
}

/// Check `opts` before serving: the profile is one, the sidecar is a trace
/// sidecar, the configuration has a `[trace]` section, and the variant names
/// one of `names` where there are several. Currency is not checked here:
/// that is the page's to ask, each time it is opened.
pub(crate) fn prepare(opts: TraceOptions, names: &[String]) -> anyhow::Result<Trace> {
    let profile = match opts.profile.as_deref() {
        None => None,
        Some(p) => Some(Profile::parse(p).ok_or_else(|| anyhow::anyhow!("--trace-profile {p:?} is not a profile; the profiles are development and release"))?),
    };
    sidecar::load(&opts.sidecar).map_err(anyhow::Error::msg)?;
    butterfly_trace::config::load_canonical(&opts.config).map_err(anyhow::Error::msg)?;
    let served = match (names.len(), opts.variant.as_deref()) {
        (1, _) => 0,
        (_, None) => anyhow::bail!(
            "--trace with {} evidence files: name the one the trace is about with --trace-variant (one of {})",
            names.len(),
            names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
        ),
        (_, Some(v)) => names.iter().position(|n| n == v).ok_or_else(|| {
            anyhow::anyhow!("--trace-variant {v:?} is not a variant being served; they are {}", names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", "))
        })?,
    };
    Ok(Trace { opts, profile, served })
}

/// The answer for the trace page, for the evidence at `path` (its text as
/// read, and parsed), with every path shown as `display` writes it.
///
/// The configuration is read from its canonical location, so the check's own
/// messages name its directory -- and the source root beneath it -- as they
/// resolve on this machine. That directory is the operator's layout, not the
/// client's business (#340): wherever it begins a path in the answer it is
/// written as the operator gave it instead.
pub(crate) fn answer(t: &Trace, path: &Path, text: &str, ev: &butterfly_model::Evidence, display: &dyn Fn(&Path) -> String, snapshot: sidecar::Snapshot) -> Value {
    let (mut v, root) = unscrubbed(t, path, text, ev, display, snapshot);
    // the directory of the configuration the answer was checked against, as
    // that load resolved it: not resolved a second time, which could differ
    // or fail and leave it in the answer
    if let Some(dir) = root {
        // the directory of the configuration as its path is shown: "" when
        // that is the working directory, however the path was given
        let shown = display(&t.opts.config);
        let given = Path::new(&shown).parent().map(|p| p.display().to_string()).unwrap_or_default();
        unroot(&mut v, &dir.display().to_string(), &given);
    }
    // and the directories of the sidecar and the configuration as they were
    // given, which a failure to read either names whatever the check
    // resolved (a file deleted, cut short or replaced while served): each
    // written as its path is shown
    for p in [&t.opts.sidecar, &t.opts.config] {
        if let (true, Some(dir)) = (p.is_absolute(), p.parent()) {
            let shown = display(p);
            let given = Path::new(&shown).parent().map(|d| d.display().to_string()).unwrap_or_default();
            unroot(&mut v, &dir.display().to_string(), &given);
        }
    }
    v
}

/// Every string in `v` with the directory `dir` written as `given` (`""` for
/// the working directory) wherever it is a path or begins one, and nowhere
/// else (see [`unroot_str`]).
fn unroot(v: &mut Value, dir: &str, given: &str) {
    match v {
        Value::String(s) => {
            if !dir.is_empty() && s.contains(dir) {
                *s = unroot_str(s, dir, given);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| unroot(x, dir, given)),
        Value::Object(o) => o.values_mut().for_each(|x| unroot(x, dir, given)),
        _ => {}
    }
}

/// A character that may be part of a path name next to the directory, so
/// that `dir` beside it is some other path (`/a/b` in `/a/bc` or `/x/a/b`).
fn joins(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '~' | '/' | '.')
}

/// `s` with each occurrence of `dir` that is a whole path or begins one
/// written as `given`: followed by `/` (a path beneath it), or by the end of
/// the text, a space, punctuation or a sentence's full stop (the directory
/// itself, as in "the source root /a/b and ..."), and not preceded by a
/// character that would make it part of a longer path.
fn unroot_str(s: &str, dir: &str, given: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find(dir) {
        out.push_str(&rest[..at]);
        let after = &rest[at + dir.len()..];
        let next = after.chars().next();
        let whole = match next {
            None | Some('/') => true,
            // a full stop ends a sentence when no name goes on after it
            Some('.') => after[1..].chars().next().is_none_or(char::is_whitespace),
            Some(c) => !joins(c),
        };
        if out.chars().last().is_some_and(joins) || !whole {
            // part of some other path: kept as it is
            out.push_str(dir);
            rest = after;
        } else if next == Some('/') {
            // a path beneath it: relative to the working directory when it
            // was given as a bare file name
            if given.is_empty() {
                rest = &after[1..];
            } else {
                out.push_str(given);
                rest = after;
            }
        } else {
            out.push_str(if given.is_empty() { "." } else { given });
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn unscrubbed(t: &Trace, path: &Path, text: &str, ev: &butterfly_model::Evidence, display: &dyn Fn(&Path) -> String, snapshot: sidecar::Snapshot) -> (Value, Option<PathBuf>) {
    let o = &t.opts;
    let place = json!({ "sidecar": display(&o.sidecar), "config": display(&o.config) });
    let refused = |state: &str, reasons: Vec<String>| {
        let mut v = json!({ "state": state, "reasons": reasons });
        v.as_object_mut().expect("an object").extend(place.as_object().expect("an object").clone());
        v
    };
    let side = match sidecar::load(&o.sidecar) {
        Ok(s) => s,
        Err(e) => return (refused("unreadable", vec![e]), None),
    };
    let cfg = match butterfly_trace::config::load_canonical(&o.config) {
        Ok(c) => c,
        // a configuration that resolves and does not parse is named where
        // it resolved: that directory is scrubbed all the same
        Err(e) => return (refused("unreadable", vec![e]), o.config.canonicalize().ok().and_then(|c| c.parent().map(Path::to_path_buf))),
    };
    let root = Some(cfg.root.clone());
    let profile = t.profile.unwrap_or(cfg.profile);
    let cur = sidecar::currency_with(&side, &cfg, profile, path, text, ev, o.variant.as_deref(), &o.tool, snapshot);
    let (Some(report), Some(binding)) = (cur.report(), cur.binding.as_ref()) else {
        let mut v = refused("stale", cur.reasons);
        v["profile"] = json!(profile.name());
        v["rebuild"] = json!(rebuild(o, path, display));
        return (v, root);
    };
    let mut report_json = serde_json::to_value(report).unwrap_or_default();
    // the configuration's path as the operator gave it, not as it resolved
    // on this machine
    report_json["config"] = json!(display(&o.config));
    let mut binding_json = serde_json::to_value(binding).unwrap_or_default();
    binding_json["evidence"]["path"] = json!(display(path));
    binding_json["config"]["path"] = json!(display(&o.config));
    let mut v = json!({
        "state": "current",
        "profile": profile.name(),
        "level": report.settings.level,
        "variant": o.variant,
        "recordedBy": side.tool,
        "checkedBy": o.tool,
        "binding": binding_json,
        "report": report_json,
        // with the evidence it was checked against, for the lines each
        // requirement claims of a function
        "view": butterfly_trace::view::build_with(report, Some(ev)),
    });
    v.as_object_mut().expect("an object").extend(place.as_object().expect("an object").clone());
    (v, root)
}

/// The `trace build` that writes this sidecar again, from this evidence,
/// against the configuration, profile and variant it is checked against:
/// each given as the operator gave it, a default left out.
fn rebuild(o: &TraceOptions, evidence: &Path, display: &dyn Fn(&Path) -> String) -> String {
    let q = |p: &Path| crate::sh_quote(&display(p));
    let mut cmd = format!("butterfly trace build --evidence {}", q(evidence));
    if o.config != Path::new("butterfly.toml") {
        cmd += &format!(" --config {}", q(&o.config));
    }
    if let Some(p) = &o.profile {
        cmd += &format!(" --profile {}", crate::sh_quote(p));
    }
    if let Some(v) = &o.variant {
        cmd += &format!(" --variant {}", crate::sh_quote(v));
    }
    if o.sidecar != Path::new("trace.json") {
        cmd += &format!(" -o {}", q(&o.sidecar));
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::unroot_str;

    #[test]
    fn the_directory_is_rewritten_where_it_is_a_path_or_begins_one_and_nowhere_else() {
        let d = "/private/tmp/p3";
        for (s, given, want) in [
            ("/private/tmp/p3/src/a.c", "proj", "proj/src/a.c"),
            ("/private/tmp/p3/src/a.c", "", "src/a.c"),
            ("outside the source root /private/tmp/p3 and 0 are excluded", "proj", "outside the source root proj and 0 are excluded"),
            ("outside the source root /private/tmp/p3 and 0 are excluded", "", "outside the source root . and 0 are excluded"),
            ("in /private/tmp/p3.", "proj", "in proj."),
            ("\"/private/tmp/p3\": cannot read", "proj", "\"proj\": cannot read"),
            ("/private/tmp/p3", "", "."),
            // other paths: a longer name, a suffix, or one it lies inside
            ("/private/tmp/p3x/a.c", "proj", "/private/tmp/p3x/a.c"),
            ("/private/tmp/p3.bak", "proj", "/private/tmp/p3.bak"),
            ("/home/private/tmp/p3/a.c", "proj", "/home/private/tmp/p3/a.c"),
            ("/private/tmp/p3/a and /private/tmp/p3", "proj", "proj/a and proj"),
        ] {
            assert_eq!(unroot_str(s, d, given), want, "{s:?} given {given:?}");
        }
    }
}
