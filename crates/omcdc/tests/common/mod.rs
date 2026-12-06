//! Shared by the tests that run QEMU: the configuration they run in, as a
//! qualified-configuration entry (BF-OMCDC-060).
#![allow(dead_code)]

use butterfly_omcdc::trace::{loaded_code_sha256, Qualified};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The machine and CPU model every test runs.
pub const MACHINE: &str = "virt";
pub const CPU: &str = "cortex-a57";

/// The other options every test run is launched with: no default
/// configuration file, no default devices (no network card, which could
/// write guest memory), no display, no monitor, no serial port, and
/// semihosting for the firmware's exit.
pub const LAUNCH: &[&str] = &["-no-user-config", "-nodefaults", "-display", "none", "-monitor", "none", "-serial", "none", "-semihosting"];

/// What the plugin records as `options` for a QEMU command line `args`
/// (everything after the program): written apart from the plugin, from the
/// rule it states, as a check on it.
pub fn options_of(args: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let name = args[i].trim_start_matches('-').to_string();
        let value = args.get(i + 1).cloned().unwrap_or_default();
        match name.as_str() {
            "M" | "machine" => {
                out.push("M".to_string());
                i += 1;
            }
            "cpu" => {
                out.push("cpu".to_string());
                i += 1;
            }
            "kernel" | "plugin" | "d" | "D" => i += 1,
            "no-user-config" => {}
            "semihosting" | "nodefaults" | "no-reboot" | "S" | "nographic" => out.push(name),
            "display" | "monitor" | "serial" => {
                out.push(format!("{name}:{value}"));
                i += 1;
            }
            "device" => {
                let props: Vec<(&str, &str)> = value.split(',').skip(1).filter_map(|p| p.split_once('=')).collect();
                let file = props.iter().find(|(k, _)| *k == "file").map(|(_, v)| *v).unwrap();
                let digest: String = Sha256::digest(std::fs::read(file).unwrap()).iter().map(|b| format!("{b:02x}")).collect();
                let cpu = props.iter().find(|(k, _)| *k == "cpu-num").map(|(_, v)| format!("cpu-num={v}+")).unwrap_or_default();
                out.push(format!("loader:{cpu}file=sha256:{digest}"));
                i += 1;
            }
            other => panic!("options_of: {other} is not an option the tests use"),
        }
        i += 1;
    }
    // In command-line order, as QEMU applies them.
    out.join(";")
}

/// A launch's options after the program, up to the kernel: the machine,
/// the CPU, then [`LAUNCH`].
pub fn launch() -> Vec<String> {
    machine_cpu().into_iter().chain(LAUNCH.iter().map(|s| s.to_string())).collect()
}

/// The `qemu-system-aarch64` on `PATH`, with links resolved.
pub fn qemu_executable() -> PathBuf {
    let path = std::env::var_os("PATH").expect("PATH");
    let found = std::env::split_paths(&path).map(|d| d.join("qemu-system-aarch64")).find(|p| p.is_file()).expect("qemu-system-aarch64 on PATH");
    found.canonicalize().unwrap()
}

/// The plugin API version of the installed QEMU, from its plugin header.
pub fn plugin_api() -> u32 {
    let header = ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"]
        .iter()
        .map(|d| Path::new(d).join("qemu-plugin.h"))
        .find_map(|p| std::fs::read_to_string(p).ok())
        .expect("qemu-plugin.h");
    header.lines().find_map(|l| l.strip_prefix("#define QEMU_PLUGIN_VERSION")?.trim().parse().ok()).expect("QEMU_PLUGIN_VERSION")
}

/// The configuration the tests run in: the installed QEMU, the plugin built
/// at `plugin`, and the machine and CPU the tests pass. In a project this
/// entry comes from the qualified-configuration list; here it is measured
/// from the same files the run uses, so only the comparison is under test.
pub fn qualified(plugin: &Path) -> Qualified {
    qualified_with(plugin, &options_of(&launch()))
}

/// The machine and CPU options every launch begins with.
pub fn machine_cpu() -> Vec<String> {
    ["-M", MACHINE, "-cpu", CPU].iter().map(|s| s.to_string()).collect()
}

/// [`qualified`], for runs launched with the guest-visible options
/// `options` (as the plugin records them).
pub fn qualified_with(plugin: &Path, options: &str) -> Qualified {
    let exe = qemu_executable();
    let version = String::from_utf8(Command::new(&exe).arg("--version").output().unwrap().stdout).unwrap().lines().next().unwrap_or("").to_string();
    Qualified {
        name: "omcdc tests".into(),
        qemu_version: version,
        qemu_sha256: loaded_code_sha256(&exe).unwrap(),
        machine: MACHINE.into(),
        cpu: CPU.into(),
        options: options.into(),
        plugin_api: plugin_api(),
        plugin_sha256: loaded_code_sha256(plugin).unwrap(),
    }
}
