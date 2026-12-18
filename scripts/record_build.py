#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""BF-MONARCH-002. Run a reviewed, tracked CI recipe in a new snapshot.

The recipe and isolated worker are trusted. A job must not read a previous
build, external project sources, or undeclared configuration. This is not
a sandbox, a signature, or a command for recording an existing build.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def run(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=Path.cwd())
    parser.add_argument("--work", type=Path, required=True, help="new directory outside the repository")
    parser.add_argument("--builder", required=True, help="reviewed CI builder/toolchain image identity")
    parser.add_argument("--language", choices=["c", "c++", "rust"], required=True)
    parser.add_argument("--system", choices=["make", "cmake", "cargo"], required=True)
    parser.add_argument("--compiler", required=True, help="actual compiler, not a wrapper")
    parser.add_argument("--object", action="append", required=True, help="analysis object relative to products, in ingest order")
    parser.add_argument("--executable", required=True, help="tested executable relative to products")
    parser.add_argument("--coverage", help="aggregate export relative to products, omit for Monarch profiles")
    parser.add_argument("--origins", help="optional debug origins relative to products")
    parser.add_argument("recipe", help="tracked executable relative to Git root")
    parser.add_argument("args", nargs=argparse.REMAINDER)
    opt = parser.parse_args()
    root = Path(run("git", "rev-parse", "--show-toplevel", cwd=opt.source)).resolve()
    work = opt.work.resolve()
    require(not work.is_relative_to(root) and not opt.work.exists(), "--work must be new and outside the checkout")
    require(opt.system in {"c": ["make", "cmake"], "c++": ["cmake"], "rust": ["cargo"]}[opt.language], "Unsupported V1 build route")
    # Preserve clang++ as argv[0]. Resolving that symlink changes the
    # driver's defaults. Hash the bytes it selects, before and after.
    compiler = Path(shutil.which(opt.compiler) or opt.compiler).absolute()
    version = run(compiler, "--version").splitlines()[0]
    if opt.language == "rust":
        real = Path(run(compiler, "--print", "sysroot")) / "bin" / "rustc"
        require(real.is_file() and sha(real) == sha(compiler), "Pass the actual compiler from rustup which rustc")
        number = version.split()[1]
        require(version.startswith("rustc ") and len(number.split(".")) == 3 and all(v.isdigit() for v in number.split(".")), "Use stable rustc")
        target = next(s[6:] for s in run(compiler, "-vV").splitlines() if s.startswith("host: "))
    else:
        require("clang version " in version, "Use Clang")
        target = run(compiler, "-dumpmachine")
    before = sha(compiler)
    revision = run("git", "--no-replace-objects", "rev-parse", "--verify", "HEAD^{commit}", cwd=root)
    require(not run("git", "status", "--porcelain", "--untracked-files=all", cwd=root), "Commit or restore the working copy first")
    work.mkdir(parents=True)
    src, products = work / "source", work / "products"
    subprocess.run(["git", "clone", "--quiet", "--no-local", "--no-checkout", str(root), str(src)], check=True)
    subprocess.run(["git", "checkout", "--quiet", "--detach", revision], cwd=src, check=True)
    require(not run("git", "status", "--porcelain", "--ignored", cwd=src), "Snapshot contains extra inputs")
    require(not (src / ".gitmodules").exists(), "Use an independently controlled recursive build for submodules")
    for name in subprocess.check_output(["git", "ls-files", "-z"], cwd=src, text=True).split("\0"):
        if name:
            path = src / name
            require(path.resolve(strict=True).is_relative_to(src) and path.is_file(), f"Uncontrolled input {name}")
    recipe = (src / opt.recipe).resolve(strict=True)
    require(recipe.is_relative_to(src), "Recipe must be in the snapshot")
    rel = str(recipe.relative_to(src))
    run("git", "ls-files", "--error-unmatch", "--", rel, cwd=src)
    products.mkdir()
    env = {k: os.environ[k] for k in ("PATH", "HOME", "TMPDIR", "SDKROOT", "RUSTUP_HOME", "CARGO_HOME", "RUSTUP_TOOLCHAIN", "LLVM_BIN") if k in os.environ}
    env.update({"BUTTERFLY_PRODUCTS": str(products), "CARGO_TARGET_DIR": str(products / "target"), "CARGO_INCREMENTAL": "0",
                "CCACHE_DISABLE": "1", {"rust": "RUSTC", "c": "CC", "c++": "CXX"}[opt.language]: str(compiler)})
    subprocess.run([str(recipe), *opt.args], check=True, cwd=src, env=env)
    require(sha(compiler) == before and run("git", "rev-parse", "HEAD", cwd=src) == revision and
            not run("git", "status", "--porcelain", "--ignored", cwd=src), "Snapshot changed during build")

    def artifact(name):
        path = products / name
        require(path.resolve(strict=True).is_relative_to(products) and path.is_file(), f"Expected new product {name}")
        return sha(path)

    companions = []
    for name in opt.object:
        member = Path(name + ".dSYM/Contents/Resources/DWARF") / Path(name).name
        if (products / member).exists():
            companions.append(artifact(member))
    record = dict(schema="butterfly-build/1", policy="clean-snapshot/1", revision=revision,
                  builder=opt.builder, system=opt.system, language=opt.language,
                  compiler=version, compiler_sha256=before, target=target, command=[rel, *opt.args],
                  executable=artifact(opt.executable), objects=[artifact(p) for p in opt.object],
                  dwarf=companions, build_info=artifact("build-info.txt"),
                  coverage=artifact(opt.coverage) if opt.coverage else None,
                  origins=artifact(opt.origins) if opt.origins else None)
    temp = work / ".record.tmp"
    with temp.open("x", encoding="utf-8") as file:
        json.dump(record, file, separators=(",", ":"), ensure_ascii=False)
    temp.rename(work / "build-record.json")
    print(work / "build-record.json")


if __name__ == "__main__":
    main()
