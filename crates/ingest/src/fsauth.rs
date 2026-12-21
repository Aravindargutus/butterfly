// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Filesystem authority: where a file butterfly opened really is, and
//! whether a path it was handed may be read at all.
//!
//! Paths reach butterfly from untrusted documents -- a coverage export names
//! the sources, an evidence file names them again for the viewer's freshness
//! check. Every such read goes through [`open_placed`]: the name is opened
//! once, and the kernel is then asked where that descriptor points, so the
//! object whose place is checked is the object the bytes come from (#1,
//! review of #21).
//!
//! A place is not a name, though. A hard-linked file has several names and
//! the kernel reports only one of them -- Linux the one it was opened by,
//! macOS whichever `F_GETPATH` settles on. An in-root name for an inode that
//! also lives outside the root therefore passed the check, and macOS lets
//! anyone hard-link a file they cannot read (#248). No kernel keeps a list of
//! an inode's names, so a regular file with more than one cannot be placed,
//! and is reported as such rather than guessed about.

use anyhow::Result;
use std::fs::{File, Metadata};
use std::path::{Path, PathBuf};

// Containment is enforced by asking the kernel where an already-open file is,
// which every supported platform answers differently and none answers
// portably. A target without an implementation must fail to build rather than
// quietly fall back to resolving the name a second time.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("butterfly needs a way to ask the kernel where an open file is; see path_of in crates/ingest/src/fsauth.rs");

/// Where an open file actually is, according to the kernel rather than to the
/// name it was opened by.
///
/// Canonicalising a name and then reading that name back is two separate
/// lookups, and between them an attacker who can write in the tree can
/// re-aim the file, or any directory above it, at something outside the
/// root. Asking the descriptor removes the second lookup.
#[cfg(target_os = "linux")]
pub fn path_of(f: &File) -> Result<PathBuf> {
    use anyhow::Context;
    use std::os::fd::AsRawFd;
    let link = format!("/proc/self/fd/{}", f.as_raw_fd());
    std::fs::read_link(&link).with_context(|| format!("asking {link} where an open file is"))
}

/// The same question, asked the way macOS answers it.
#[cfg(target_os = "macos")]
pub fn path_of(f: &File) -> Result<PathBuf> {
    use std::ffi::OsStr;
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let mut buf = [0u8; libc::PATH_MAX as usize];
    // F_GETPATH writes the path of the open file into a PATH_MAX buffer
    if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETPATH, buf.as_mut_ptr()) } == -1 {
        anyhow::bail!("asking the kernel where an open file is: {}", std::io::Error::last_os_error());
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Ok(PathBuf::from(OsStr::from_bytes(&buf[..end])))
}

/// Where an opened file stands relative to the root it was meant to be in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Its only name is inside the root.
    Inside,
    /// The kernel places it outside the root.
    Outside,
    /// A regular file with this many names. Where the others are cannot be
    /// found out, so whether it is inside the root cannot be established.
    Linked(u64),
}

/// A file opened once, with what the kernel says about that descriptor.
/// Nothing in it has been read yet.
#[derive(Debug)]
pub struct Placed {
    pub file: File,
    /// Where the kernel says it is.
    pub real: PathBuf,
    pub meta: Metadata,
    pub standing: Standing,
}

/// Open `name` once and place it relative to `root`, which must already be
/// canonical (the caller resolves the operator's root once, not per file).
///
/// Opened `O_NONBLOCK`, so a fifo planted among the files cannot hang the
/// open; the caller rejects anything that is not a regular file. The only
/// `Err` is an open or `fstat` that failed, or a kernel that would not say
/// where the file is -- a refusal to place it is a [`Standing`], not an
/// error, so the caller can apply an operator's override to it.
pub fn open_placed(root: &Path, name: &Path) -> std::io::Result<Placed> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(name)?;
    let real = path_of(&file).map_err(|e| std::io::Error::other(e.to_string()))?;
    let meta = file.metadata()?;
    let standing = if !real.starts_with(root) {
        Standing::Outside
    } else if meta.is_file() && meta.nlink() > 1 {
        Standing::Linked(meta.nlink())
    } else {
        Standing::Inside
    };
    Ok(Placed { file, real, meta, standing })
}

/// Why a file refused as [`Standing::Linked`] was refused, shared so the
/// ingest error and the viewer's freshness reason say the same thing.
pub const LINKED_REASON: &str = "the kernel reports only one of a file's names, so whether every name for it is inside the root cannot be established";

/// Open the file at `path` itself, refusing a symlink there (#341).
///
/// For a file butterfly found by its name in a directory rather than one the
/// operator named: a link planted under that name would otherwise hand the
/// read -- and, for `build-info.txt`, the evidence -- whatever it points at.
/// `O_NOFOLLOW` makes the refusal part of the open, so there is no window
/// between a check and the read in which the name could be re-aimed; only
/// the final component is held to it, because the directory above is the
/// one the operator chose. `O_NONBLOCK`, as in [`open_placed`], so a fifo
/// cannot hang the open; the caller's `fstat` rejects anything that is not a
/// regular file.
pub fn open_nofollow(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC).open(path).map_err(|e| {
        // ELOOP is how both kernels say "a symlink, and you asked not to follow it"
        if e.raw_os_error() == Some(libc::ELOOP) {
            std::io::Error::other("it is a symlink")
        } else {
            e
        }
    })
}

/// Open a file discovered by name in a build directory, refusing both symlinks
/// (#341) and hard-linked regular files (#248).
///
/// On macOS any user who can write to a shared build directory can hard-link a
/// file they cannot read into it (`ln ~/.aws/credentials build-info.txt`);
/// `O_NOFOLLOW` alone does not catch that. Checking `fstat`'s `nlink` on the
/// already-open descriptor closes the window without a second path lookup.
pub fn open_discovered(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::MetadataExt;
    let file = open_nofollow(path)?;
    let meta = file.metadata()?;
    if meta.is_file() && meta.nlink() > 1 {
        return Err(std::io::Error::other(format!("it has {} hard links ({LINKED_REASON})", meta.nlink())));
    }
    Ok(file)
}

// ---- a directory the build owns -----------------------------------------
//
// `butterfly build` cleans and refills `out/<variant>` and `out/coverage`.
// Checking once that such a directory is a real one and then addressing what
// is in it by path resolves the directory again at every step, so a swap of
// `out/<variant>` for a symlink after the check redirected the clean into the
// link's target (#343). A [`HeldDir`] is the checked directory, held open:
// everything the build removes or recreates in it is done relative to that
// descriptor (`unlinkat`, `mkdirat`, `openat` with `O_NOFOLLOW`), as
// [`write_atomic`] does for a file, so no step can be redirected after the
// check.

/// What is at a name in a [`HeldDir`], asked without following a symlink.
#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Absent,
    /// A symlink, with where it points.
    Symlink(PathBuf),
    Dir,
    /// Anything else: a regular file, a fifo, a socket.
    Other,
}

/// A directory opened once, by a name whose final component is not a
/// symlink, and used from then on only through the descriptor.
#[derive(Debug)]
pub struct HeldDir {
    file: File,
    path: PathBuf,
}

/// Open the directory `name` in `dir` -- or at `path` when `dir` is `None` --
/// refusing a symlink there.
///
/// A trailing `/` or `/.` names the directory a link points to, and the
/// kernel follows the link before `O_NOFOLLOW` applies, so `link/` would open
/// what `link` is refused for: the name is opened as its components spell
/// it, which drops both. A link is refused as "it is a symlink", which the
/// kernels say as ELOOP (Linux) or ENOTDIR (macOS).
fn open_dir_nofollow(dir: Option<&File>, name: &Path) -> std::io::Result<File> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let name: PathBuf = name.components().collect();
    let c = cstr(name.as_os_str())?;
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    let at = dir.map_or(libc::AT_FDCWD, |d| d.as_raw_fd());
    let fd = unsafe { libc::openat(at, c.as_ptr(), flags) };
    if fd < 0 {
        let e = std::io::Error::last_os_error();
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let link = matches!(e.raw_os_error(), Some(libc::ELOOP) | Some(libc::ENOTDIR))
            && unsafe { libc::fstatat(at, c.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } == 0
            && (st.st_mode & libc::S_IFMT) == libc::S_IFLNK;
        return Err(if link { std::io::Error::other(IsSymlink) } else { e });
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// A symlink where a directory of its own was asked for, as the kernels'
/// ELOOP and ENOTDIR for one are reported.
#[derive(Debug)]
struct IsSymlink;

impl std::fmt::Display for IsSymlink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("it is a symlink")
    }
}

impl std::error::Error for IsSymlink {}

/// `..` after a symlink. The kernel takes `link/..` for the parent of where
/// the link points, not for the directory the link is in, so the name leads
/// somewhere it does not say: `build/..`, with `build` a link, wrote into
/// the parent of the link's target (review of 30e4bed).
#[derive(Debug)]
pub struct DotDotAfterLink(pub PathBuf);

impl std::fmt::Display for DotDotAfterLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "`..` after the symlink {} names the parent of where the link points, not the directory the link is in; name the directory without `..` after a symlink",
            self.0.display()
        )
    }
}

impl std::error::Error for DotDotAfterLink {}

/// The first symlink in `path` that a `..` follows, if any: a `..` that
/// leaves a link, which names the parent of the link's target, or one that
/// comes back to it from a directory inside it, which names the target as
/// the link itself would. A `..` from a directory inside a link's target to
/// another below the link is the same directory whichever way it is read.
pub fn link_before_dotdot(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let mut at = PathBuf::new();
    // the names `..` may go back over: each as written, and whether a link
    let mut names: Vec<(PathBuf, bool)> = Vec::new();
    for c in path.components() {
        match c {
            Component::ParentDir if !names.is_empty() => {
                let (left, link) = names.pop().unwrap_or_default();
                if link {
                    return Some(left);
                }
                if let Some((back, true)) = names.last() {
                    return Some(back.clone());
                }
            }
            Component::Normal(_) => {
                at.push(c);
                let link = std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink());
                names.push((at.clone(), link));
                continue;
            }
            _ => {}
        }
        at.push(c);
    }
    None
}

/// Whether two open files are the same file.
fn same_file(a: &File, b: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((a.metadata(), b.metadata()), (Ok(x), Ok(y)) if (x.dev(), x.ino()) == (y.dev(), y.ino()))
}

/// The names in the directory open as `dir`, without `.` and `..`.
fn names_in(dir: &File) -> std::io::Result<Vec<std::ffi::OsString>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    // fdopendir takes the descriptor over, so it gets a copy of its own
    let fd = cvt(unsafe { libc::fcntl(dir.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) })?;
    let d = unsafe { libc::fdopendir(fd) };
    if d.is_null() {
        let e = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(e);
    }
    // a descriptor shares its offset with its copies: start from the top
    unsafe { libc::rewinddir(d) };
    let mut out = Vec::new();
    loop {
        let ent = unsafe { libc::readdir(d) };
        if ent.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) };
        if name.to_bytes() != b"." && name.to_bytes() != b".." {
            out.push(std::ffi::OsStr::from_bytes(name.to_bytes()).to_os_string());
        }
    }
    unsafe { libc::closedir(d) };
    Ok(out)
}

/// Remove the directory `name` in `dir` and everything under it, through
/// descriptors all the way down: each level is opened `O_NOFOLLOW` relative
/// to its parent, and a symlink anywhere in the tree is unlinked as itself.
fn remove_tree_at(dir: &File, name: &std::ffi::OsStr) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let sub = open_dir_nofollow(Some(dir), Path::new(name))?;
    for n in names_in(&sub)? {
        let c = cstr(&n)?;
        match stat_at(&sub, &c) {
            Some(st) if (st.st_mode & libc::S_IFMT) == libc::S_IFDIR => remove_tree_at(&sub, &n)?,
            Some(_) => {
                cvt(unsafe { libc::unlinkat(sub.as_raw_fd(), c.as_ptr(), 0) })?;
            }
            None => {}
        }
    }
    let c = cstr(name)?;
    cvt(unsafe { libc::unlinkat(dir.as_raw_fd(), c.as_ptr(), libc::AT_REMOVEDIR) })?;
    Ok(())
}

impl HeldDir {
    /// Open the directory at `path`, refusing a symlink as its final
    /// component. The directories above it are resolved once, now: they are
    /// the ones the operator chose. `..` after a symlink is refused: it names
    /// the parent of the link's target, not of the link.
    pub fn open(path: &Path) -> std::io::Result<HeldDir> {
        if let Some(link) = link_before_dotdot(path) {
            return Err(std::io::Error::other(DotDotAfterLink(link)));
        }
        Ok(HeldDir { file: open_dir_nofollow(None, path)?, path: path.to_path_buf() })
    }

    /// The final component of the name it was opened by.
    pub fn name(&self) -> &std::ffi::OsStr {
        self.path.file_name().unwrap_or_default()
    }

    /// The same directory, named as the kernel names it now: every link on
    /// the way resolved.
    pub fn at_real_path(self) -> Result<HeldDir> {
        let path = path_of(&self.file)?;
        Ok(HeldDir { file: self.file, path })
    }

    /// Make the directory `name` here.
    pub fn mkdir(&self, name: &std::ffi::OsStr) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        let c = cstr(name)?;
        cvt(unsafe { libc::mkdirat(self.file.as_raw_fd(), c.as_ptr(), 0o777) })?;
        Ok(())
    }

    /// Whether `name` here is the directory `dir` itself: a directory of its
    /// own, not a link to it nor another directory made in its place.
    pub fn holds(&self, name: &std::ffi::OsStr, dir: &HeldDir) -> bool {
        open_dir_nofollow(Some(&self.file), Path::new(name)).is_ok_and(|f| same_file(&f, &dir.file))
    }

    /// Whether `name` here is a regular file, asked without following a
    /// symlink.
    pub fn has_file(&self, name: &std::ffi::OsStr) -> bool {
        cstr(name).ok().and_then(|c| stat_at(&self.file, &c)).is_some_and(|st| (st.st_mode & libc::S_IFMT) == libc::S_IFREG)
    }

    /// Start `cmd` in this directory. The child changes to it through a
    /// descriptor of its own, never by the name, so neither the command nor
    /// an output it writes by a relative name can be moved by a link put
    /// where the directory was (review of 30e4bed).
    pub fn start_in(&self, cmd: &mut std::process::Command) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        use std::os::unix::process::CommandExt;
        // kept open by the command for as long as it may start
        let dir = self.file.try_clone()?;
        // SAFETY: fchdir is async-signal-safe, and runs in the child between
        // fork and exec on a descriptor open in it.
        unsafe {
            cmd.pre_exec(move || if libc::fchdir(dir.as_raw_fd()) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) });
        }
        Ok(())
    }

    /// The directory `name` in this one, opened through this one's
    /// descriptor and refusing a symlink there (#20 review).
    pub fn subdir(&self, name: &std::ffi::OsStr) -> std::io::Result<HeldDir> {
        Ok(HeldDir { file: open_dir_nofollow(Some(&self.file), Path::new(name))?, path: self.path.join(name) })
    }

    /// The file `name` in this one, opened for reading through this one's
    /// descriptor, refusing a symlink there and not blocking on a fifo; the
    /// caller's `fstat` rejects anything that is not a regular file.
    pub fn open_file(&self, name: &std::ffi::OsStr) -> std::io::Result<File> {
        use std::os::fd::{AsRawFd, FromRawFd};
        let c = cstr(name)?;
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
        let fd = unsafe { libc::openat(self.file.as_raw_fd(), c.as_ptr(), flags) };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            return Err(if e.raw_os_error() == Some(libc::ELOOP) { std::io::Error::other("it is a symlink") } else { e });
        }
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    /// The name it was opened by -- for messages, and for the commands that
    /// can only be given a path. What the build itself removes or recreates
    /// goes through the descriptor, never through this.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What is at `name` here, without following a symlink.
    pub fn entry(&self, name: &std::ffi::OsStr) -> std::io::Result<Entry> {
        let c = cstr(name)?;
        Ok(match stat_at(&self.file, &c) {
            None => Entry::Absent,
            Some(st) if is_link(&st) => Entry::Symlink(read_link_at(&self.file, &c).unwrap_or_default()),
            Some(st) if (st.st_mode & libc::S_IFMT) == libc::S_IFDIR => Entry::Dir,
            Some(_) => Entry::Other,
        })
    }

    /// The names here, without `.` and `..`.
    pub fn names(&self) -> std::io::Result<Vec<std::ffi::OsString>> {
        names_in(&self.file)
    }

    /// Unlink `name` here: a file, or a symlink as itself. A directory is
    /// refused by the kernel.
    pub fn unlink(&self, name: &std::ffi::OsStr) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        let c = cstr(name)?;
        cvt(unsafe { libc::unlinkat(self.file.as_raw_fd(), c.as_ptr(), 0) })?;
        Ok(())
    }

    /// Remove the directory `name` here and everything in it, never leaving
    /// this directory: a symlink in the tree is removed, not followed.
    pub fn remove_tree(&self, name: &std::ffi::OsStr) -> std::io::Result<()> {
        remove_tree_at(&self.file, name)
    }

    /// The bytes of the regular file `name` here, opened relative to this
    /// descriptor with `O_NOFOLLOW`: a symlink, a directory or anything else
    /// that is not a regular file is refused.
    pub fn read(&self, name: &std::ffi::OsStr) -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        use std::os::fd::{AsRawFd, FromRawFd};
        let c = cstr(name)?;
        let fd = unsafe { libc::openat(self.file.as_raw_fd(), c.as_ptr(), libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut f = unsafe { File::from_raw_fd(fd) };
        if !f.metadata()?.is_file() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{} is not a regular file", self.path.join(name).display())));
        }
        let mut b = Vec::new();
        f.read_to_end(&mut b)?;
        Ok(b)
    }

    /// Publish `bytes` at `name` here: written to an exclusively created
    /// temporary file in this directory, flushed, and renamed over `name`
    /// through this descriptor, then the directory flushed. A reader sees the
    /// old entry or the new one; a link at `name` is replaced, never written
    /// through; nothing else here is touched. On failure `name` is as it was.
    pub fn publish(&self, name: &std::ffi::OsStr, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::fd::AsRawFd;
        let cname = cstr(name)?;
        let (tmp, mut f) = create_exclusive_at(&self.file, name)?;
        let mut write = || -> std::io::Result<()> {
            f.write_all(bytes)?;
            f.flush()?;
            f.sync_all()?;
            cvt(unsafe { libc::renameat(self.file.as_raw_fd(), tmp.as_ptr(), self.file.as_raw_fd(), cname.as_ptr()) })?;
            Ok(())
        };
        match write() {
            Ok(()) => {
                let _ = self.file.sync_all();
                Ok(())
            }
            Err(e) => {
                unsafe { libc::unlinkat(self.file.as_raw_fd(), tmp.as_ptr(), 0) };
                Err(e)
            }
        }
    }

    /// Create the file `name` here with `bytes`, only if nothing is there:
    /// opened `O_CREAT | O_EXCL | O_NOFOLLOW` through this descriptor, so
    /// neither a file, a directory nor a link (dangling or not) at the name
    /// is ever replaced or written through. Flushed, with the directory.
    /// A failure after the create leaves the incomplete file, for the
    /// caller to report: it is never removed by name, which another may
    /// hold by then.
    pub fn create_new(&self, name: &std::ffi::OsStr, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::fd::{AsRawFd, FromRawFd};
        let c = cstr(name)?;
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let fd = unsafe { libc::openat(self.file.as_raw_fd(), c.as_ptr(), flags, 0o666 as libc::c_uint) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut f = unsafe { File::from_raw_fd(fd) };
        f.write_all(bytes)?;
        f.flush()?;
        f.sync_all()?;
        let _ = self.file.sync_all();
        Ok(())
    }

    /// The device and inode of this directory, as it is held: what a plan
    /// binds, so that a directory moved or put in its place is noticed.
    pub fn identity(&self) -> std::io::Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        let m = self.file.metadata()?;
        Ok((m.dev(), m.ino()))
    }

    /// An empty directory at `name` here, whatever was there, held open in
    /// turn.
    pub fn fresh_subdir(&self, name: &std::ffi::OsStr) -> std::io::Result<HeldDir> {
        use std::os::fd::AsRawFd;
        match self.entry(name)? {
            Entry::Absent => {}
            Entry::Dir => self.remove_tree(name)?,
            Entry::Symlink(_) | Entry::Other => self.unlink(name)?,
        }
        let c = cstr(name)?;
        cvt(unsafe { libc::mkdirat(self.file.as_raw_fd(), c.as_ptr(), 0o777) })?;
        Ok(HeldDir { file: open_dir_nofollow(Some(&self.file), Path::new(name))?, path: self.path.join(name) })
    }
}

// ---- a directory a command may make, replace or link ---------------------
//
// `run` reads and writes its build directory after the build script ran,
// and `build` its output directories after each command it runs. Checking
// only the directory's own name after the command let a link the command
// put above it be followed (`out` a link, for `--out-dir out/build`), and
// what was read by the name afterwards came from wherever it led then
// (review of 30e4bed).
//
// The directories above that are there before the command are the ones the
// operator chose, links among them included -- macOS's /tmp is one -- and
// are held open then, as the name leads to them. After the command, the
// rest of the name is opened from the deepest of them still at its name,
// one component at a time and refusing a symlink: a link the command made,
// at the directory or above it, is never followed, and a directory it
// removed and made again is found.

/// A symlink on the way to a directory an [`Anchor`] names, where none was
/// when it was anchored: the name up to and including the link.
#[derive(Debug)]
pub struct SymlinkAt(pub PathBuf);

impl std::fmt::Display for SymlinkAt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is a symlink", self.0.display())
    }
}

impl std::error::Error for SymlinkAt {}

/// The symlink an error from [`Anchor::open`] names, if that is why it
/// failed.
pub fn symlink_at(e: &std::io::Error) -> Option<&Path> {
    e.get_ref().and_then(|i| i.downcast_ref::<SymlinkAt>()).map(|s| s.0.as_path())
}

/// The first `k` components of `path`: the working directory for none.
fn leading(path: &Path, k: usize) -> PathBuf {
    if k == 0 {
        PathBuf::from(".")
    } else {
        path.components().take(k).collect()
    }
}

/// A directory's name, taken before a command that may make, replace or link
/// it, to open it after the command as the operator named it; see the
/// section above.
#[derive(Debug)]
pub struct Anchor {
    /// The name, its components collected: no trailing `/` or `/.`.
    path: PathBuf,
    /// Each directory above it that was there when anchored, by how many of
    /// the name's components lead to it, held as the name led to it then.
    held: Vec<(usize, File)>,
}

impl Anchor {
    /// Anchor `path` now. `..` after a symlink is refused, as by
    /// [`HeldDir::open`].
    pub fn new(path: &Path) -> std::io::Result<Anchor> {
        use std::os::unix::fs::OpenOptionsExt;
        let path: PathBuf = path.components().collect();
        if path.as_os_str().is_empty() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "an empty directory name"));
        }
        if let Some(link) = link_before_dotdot(&path) {
            return Err(std::io::Error::other(DotDotAfterLink(link)));
        }
        let mut held = Vec::new();
        // the directories above it, and a root of its own: `/` has none above
        let first = usize::from(path.has_root());
        for k in first..path.components().count().max(first + 1) {
            match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC).open(leading(&path, k)) {
                Ok(f) => held.push((k, f)),
                Err(_) => break,
            }
        }
        Ok(Anchor { path, held })
    }

    /// The name anchored.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The directory the name leads to now, opened from the deepest
    /// directory held that is still at its name. A symlink on the rest of
    /// the way is a [`SymlinkAt`]; nothing there is `NotFound`, and a file
    /// `NotADirectory`.
    pub fn open(&self) -> std::io::Result<HeldDir> {
        use std::os::unix::fs::MetadataExt;
        for (k, f) in self.held.iter().rev() {
            let (Ok(now), Ok(then)) = (std::fs::metadata(leading(&self.path, *k)), f.metadata()) else { continue };
            if (now.dev(), now.ino()) == (then.dev(), then.ino()) {
                return self.walk(*k, f);
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("no directory above {} is still the one it was", self.path.display())))
    }

    fn walk(&self, k: usize, from: &File) -> std::io::Result<HeldDir> {
        use std::path::Component;
        let mut dir = from.try_clone()?;
        let mut at: PathBuf = self.path.components().take(k).collect();
        for c in self.path.components().skip(k) {
            at.push(c);
            let name = match c {
                Component::Normal(n) => Path::new(n),
                Component::ParentDir => Path::new(".."),
                // `.` leads only, and a root is always held
                _ => continue,
            };
            dir = open_dir_nofollow(Some(&dir), name).map_err(|e| {
                if e.get_ref().is_some_and(|i| i.is::<IsSymlink>()) {
                    std::io::Error::other(SymlinkAt(at.clone()))
                } else {
                    std::io::Error::new(e.kind(), format!("{}: {e}", at.display()))
                }
            })?;
        }
        Ok(HeldDir { file: dir, path: self.path.clone() })
    }

    /// Whether the name still leads to `dir`, as [`open`](Self::open) finds
    /// it now; why not, if it does not.
    pub fn leads_to(&self, dir: &HeldDir) -> std::result::Result<(), String> {
        match self.open() {
            Ok(now) if same_file(&now.file, &dir.file) => Ok(()),
            Ok(_) => Err("another directory is there now".into()),
            Err(e) => Err(e.to_string()),
        }
    }
}

// ---- replacing an output ------------------------------------------------
//
// An output is written to a uniquely named temporary file beside the
// destination, flushed to disk, and renamed over the top. The rename replaces
// the directory entry itself, which is what makes it both atomic -- a reader
// sees the old document or the new one, never a partial one -- and
// symlink-proof: a link at the destination is replaced rather than written
// through (#2).
//
// The temporary file is created `O_CREAT|O_EXCL|O_NOFOLLOW`: a name planted
// as a link to something butterfly may write makes the create fail, never
// truncates the target (review of #22).
//
// Every step is relative to one descriptor for the destination's directory,
// opened once at the start. Doing them by path resolved the directory again
// at each step, so a directory swapped for a link to somewhere else between
// the create and the rename moved the write with it (#248). The directory
// the operator named is resolved exactly once -- through any symlinks in it,
// because that is the directory they chose (macOS's own /tmp and /var are
// links) -- and nothing after that is looked up by name outside it.

/// What the write had to do to the destination, for the caller to report.
#[derive(Debug, PartialEq, Eq)]
pub enum Wrote {
    /// A regular file (or nothing) was there.
    Normally,
    /// The destination was a symlink. It was replaced, not written through;
    /// the target it pointed at is untouched.
    ReplacedSymlink(PathBuf),
}

fn cstr(name: &std::ffi::OsStr) -> std::io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(name.as_bytes()).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "a file name with a NUL byte in it"))
}

/// Check a libc return value, turning -1 into the OS error.
fn cvt(r: libc::c_int) -> std::io::Result<libc::c_int> {
    if r == -1 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

/// What is at `name` in `dir`, asked without following a final symlink.
fn stat_at(dir: &File, name: &std::ffi::CStr) -> Option<libc::stat> {
    use std::os::fd::AsRawFd;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    (unsafe { libc::fstatat(dir.as_raw_fd(), name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } == 0).then_some(st)
}

/// The mode a new output takes over from what is already at its name, if any.
///
/// An existing output's permissions are the operator's, not ours -- but only
/// a real file's, and only one the operator owns. Through a symlink the mode
/// would be that of whatever it points at; a file someone else planted here
/// carries their choice of mode, and a world-writable one would let them edit
/// the output after it is written (#336). In either case the new file keeps
/// the mode it was created with. The setuid, setgid and sticky bits are never
/// carried over.
fn inherited_mode(st: &libc::stat, euid: libc::uid_t) -> Option<libc::mode_t> {
    ((st.st_mode & libc::S_IFMT) == libc::S_IFREG && st.st_uid == euid).then_some(st.st_mode & 0o777)
}

fn is_link(st: &libc::stat) -> bool {
    (st.st_mode & libc::S_IFMT) == libc::S_IFLNK
}

fn read_link_at(dir: &File, name: &std::ffi::CStr) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    let n = unsafe { libc::readlinkat(dir.as_raw_fd(), name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    (n >= 0).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&buf[..n as usize])))
}

/// A name beside the destination that an onlooker cannot predict.
///
/// Unpredictability is not what makes the write safe -- the exclusive create
/// is -- but a guessable name lets anyone who can write in the directory
/// occupy every candidate and keep the output from ever being saved. The
/// digest is over the things that separate one attempt from another: the
/// process, a counter within it, the clock, and the address of a stack
/// local, which the allocator and ASLR both move.
fn temp_name(name: &std::ffi::OsStr) -> std::ffi::OsString {
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);

    let here = 0u8;
    let mut h = Sha256::new();
    h.update(std::process::id().to_le_bytes());
    h.update(N.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_le_bytes());
    h.update((std::ptr::addr_of!(here) as usize).to_le_bytes());
    h.update(name.as_bytes());
    let tag = h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect::<String>();
    let mut t = std::ffi::OsString::from(".");
    t.push(name);
    t.push(format!(".tmp-{tag}"));
    t
}

/// Create the temporary file in `dir`, or fail -- never open something
/// already there. The retry only covers the vanishingly unlikely honest
/// collision; a directory an attacker floods eventually reports that it
/// could not create the file, which is the correct outcome -- the
/// destination is left as it was.
fn create_exclusive_at(dir: &File, name: &std::ffi::OsStr) -> std::io::Result<(std::ffi::CString, File)> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let mut last = None;
    for _ in 0..32 {
        let tmp = cstr(&temp_name(name))?;
        // The mode `File::create` would have given, masked by umask as
        // open(2) does, so a first output is as readable as it always was.
        // An existing destination's mode is copied over before any byte is
        // written.
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let fd = unsafe { libc::openat(dir.as_raw_fd(), tmp.as_ptr(), flags, 0o666 as libc::c_uint) };
        if fd >= 0 {
            return Ok((tmp, unsafe { File::from_raw_fd(fd) }));
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(e);
        }
        last = Some(e);
    }
    Err(last.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free temporary name")))
}

/// Write `bytes` to `dest`, atomically, without following a symlink there
/// and without resolving its directory more than once.
///
/// On any failure the destination is left exactly as it was and the
/// temporary file is removed, so the last complete document survives.
pub fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<Wrote> {
    write_atomic_until(dest, bytes, None)
}

/// [`write_atomic`] with a write failure injected after the first `n`
/// bytes reached the file, so the cleanup of a write that fails part-way
/// can be tested (Module 05 F0, I12). Debug builds only.
#[cfg(debug_assertions)]
pub fn write_atomic_failing_after(dest: &Path, bytes: &[u8], n: usize) -> std::io::Result<Wrote> {
    write_atomic_until(dest, bytes, Some(n))
}

fn write_atomic_until(dest: &Path, bytes: &[u8], fail_after: Option<usize>) -> std::io::Result<Wrote> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    let name = dest.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{} does not name a file", dest.display())))?;
    let dir_path = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC).open(dir_path)?;
    let cname = cstr(name)?;

    let existing = stat_at(&dir, &cname);
    let link = existing.as_ref().filter(|st| is_link(st)).map(|_| read_link_at(&dir, &cname).unwrap_or_default());
    let (tmp, mut f) = create_exclusive_at(&dir, name)?;
    let mut write = || -> std::io::Result<()> {
        if let Some(mode) = existing.as_ref().and_then(|st| inherited_mode(st, unsafe { libc::geteuid() })) {
            cvt(unsafe { libc::fchmod(f.as_raw_fd(), mode) })?;
        }
        if let Some(n) = fail_after {
            f.write_all(&bytes[..n.min(bytes.len())])?;
            f.flush()?;
            return Err(std::io::Error::other(format!("injected write failure after {n} bytes")));
        }
        f.write_all(bytes)?;
        f.flush()?;
        f.sync_all()?;
        cvt(unsafe { libc::renameat(dir.as_raw_fd(), tmp.as_ptr(), dir.as_raw_fd(), cname.as_ptr()) })?;
        Ok(())
    };
    match write() {
        Ok(()) => {
            // the rename itself is only durable once the directory entry is
            let _ = dir.sync_all();
            Ok(match link {
                Some(target) => Wrote::ReplacedSymlink(target),
                None => Wrote::Normally,
            })
        }
        Err(e) => {
            unsafe { libc::unlinkat(dir.as_raw_fd(), tmp.as_ptr(), 0) };
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn create_new_never_replaces_or_follows_what_is_at_the_name() {
        let d = scratch("create-new");
        let held = HeldDir::open(&d).unwrap();
        held.create_new("a".as_ref(), b"new").unwrap();
        assert_eq!(fs::read(d.join("a")).unwrap(), b"new");
        assert!(held.create_new("a".as_ref(), b"again").is_err(), "an existing file");
        assert_eq!(fs::read(d.join("a")).unwrap(), b"new");
        fs::create_dir(d.join("dir")).unwrap();
        assert!(held.create_new("dir".as_ref(), b"x").is_err(), "a directory");
        std::os::unix::fs::symlink(d.join("target"), d.join("dangling")).unwrap();
        assert!(held.create_new("dangling".as_ref(), b"x").is_err(), "a dangling link");
        assert!(!d.join("target").exists(), "not created through the link");
        std::os::unix::fs::symlink(d.join("a"), d.join("link")).unwrap();
        assert!(held.create_new("link".as_ref(), b"x").is_err(), "a link to a file");
        assert_eq!(fs::read(d.join("a")).unwrap(), b"new");
    }

    fn scratch(tag: &str) -> PathBuf {
        butterfly_testsupport::scratch_dir(&format!("fsauth-{tag}"))
    }

    fn stat_of(kind: libc::mode_t, perm: libc::mode_t, uid: libc::uid_t) -> libc::stat {
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        st.st_mode = kind | perm;
        st.st_uid = uid;
        st
    }

    /// A planted file's mode is not taken over, and the special bits never
    /// are (#336). A file owned by someone else cannot be made here without
    /// root, so the decision is checked directly.
    #[test]
    fn only_the_operators_own_file_lends_its_mode_and_never_its_special_bits() {
        let me: libc::uid_t = 501;
        assert_eq!(inherited_mode(&stat_of(libc::S_IFREG, 0o640, me), me), Some(0o640), "the operator's own permissions stand");
        assert_eq!(inherited_mode(&stat_of(libc::S_IFREG, 0o6755, me), me), Some(0o755), "setuid and setgid are dropped");
        assert_eq!(inherited_mode(&stat_of(libc::S_IFREG, 0o1777, me), me), Some(0o777), "the sticky bit is dropped");
        assert_eq!(inherited_mode(&stat_of(libc::S_IFREG, 0o666, me + 1), me), None, "a file someone else planted lends nothing");
        assert_eq!(inherited_mode(&stat_of(libc::S_IFLNK, 0o777, me), me), None, "nor does a symlink");
        assert_eq!(inherited_mode(&stat_of(libc::S_IFDIR, 0o777, me), me), None, "nor a directory");
    }

    #[test]
    fn rewriting_an_own_output_keeps_its_permissions_but_not_setuid() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch("mode");
        let dest = d.join("evidence.json");
        fs::write(&dest, b"old").unwrap();
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&dest, b"new").unwrap();
        assert_eq!(fs::metadata(&dest).unwrap().permissions().mode() & 0o7777, 0o640);
        assert_eq!(fs::read(&dest).unwrap(), b"new");

        fs::set_permissions(&dest, fs::Permissions::from_mode(0o4644)).unwrap();
        write_atomic(&dest, b"newer").unwrap();
        assert_eq!(fs::metadata(&dest).unwrap().permissions().mode() & 0o7777, 0o644, "setuid is not carried onto the new output");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn the_temporary_name_cannot_be_guessed_from_the_destination() {
        let d = scratch("tmpname");
        let dir = File::open(&d).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..64 {
            let (tmp, f) = create_exclusive_at(&dir, std::ffi::OsStr::new("resolutions.json")).unwrap();
            drop(f);
            let name = tmp.to_string_lossy().into_owned();
            assert!(seen.insert(name.clone()), "the same temporary name came up twice: {name}");
            assert!(!name.contains(&format!("tmp-{}-", std::process::id())), "the name still spells out the process id and a counter: {name}");
            fs::remove_file(d.join(&name)).unwrap();
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// The exclusive create is the guarantee: anything already at the chosen
    /// name -- a symlink most of all -- makes the create fail rather than
    /// truncate what it points at. Occupy the name and the writer moves on.
    #[test]
    fn an_occupied_name_is_never_opened() {
        let d = scratch("occupied");
        let dir = File::open(&d).unwrap();
        let victim = d.join("victim.json");
        fs::write(&victim, "PRECIOUS").unwrap();
        let squatted = temp_name(std::ffi::OsStr::new("resolutions.json"));
        std::os::unix::fs::symlink(&victim, d.join(&squatted)).unwrap();

        let (tmp, f) = create_exclusive_at(&dir, std::ffi::OsStr::new("resolutions.json")).unwrap();
        drop(f);
        assert_ne!(tmp.to_string_lossy(), squatted.to_string_lossy(), "the occupied name was not reused");
        assert_eq!(fs::read_to_string(&victim).unwrap(), "PRECIOUS", "and nothing was written through it");
        let _ = fs::remove_dir_all(&d);
    }

    /// The directory is bound once. Swapping it for a link to somewhere else
    /// after the descriptor is open does not move the write: it lands in the
    /// directory the operator named, and the other place is untouched.
    #[test]
    fn swapping_the_directory_after_it_is_bound_does_not_move_the_write() {
        let d = scratch("swap");
        let out = d.join("out");
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(&out).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        let dir = File::open(&out).unwrap();
        // the operator's directory moves away and a link takes its name
        fs::rename(&out, d.join("moved")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &out).unwrap();

        let (tmp, f) = create_exclusive_at(&dir, std::ffi::OsStr::new("cache.json")).unwrap();
        drop(f);
        assert!(d.join("moved").join(tmp.to_str().unwrap()).exists(), "the file was created in the bound directory");
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0, "and nothing appeared where the link points");
        let _ = fs::remove_dir_all(&d);
    }

    /// A held directory is cleaned through its descriptor, all the way down:
    /// a link in the tree is removed as itself, and the directory moved away
    /// and replaced by a link after it was opened is still the one cleaned
    /// (#343).
    #[test]
    fn a_held_directory_is_cleaned_through_its_descriptor_never_through_a_link() {
        use std::ffi::OsStr;
        let d = scratch("held");
        let outside = d.join("outside");
        fs::create_dir_all(outside.join("obj")).unwrap();
        fs::write(outside.join("obj/precious"), "keep").unwrap();
        let v = d.join("v");
        fs::create_dir_all(v.join("obj/deep/er")).unwrap();
        fs::write(v.join("obj/deep/er/old.o"), "old").unwrap();
        std::os::unix::fs::symlink(&outside, v.join("obj/deep/link")).unwrap();

        // a symlink as the final component is refused outright, also when a
        // trailing slash names the directory it points to; a directory's own
        // name with one opens
        std::os::unix::fs::symlink(&outside, d.join("alias")).unwrap();
        for name in ["alias", "alias/", "alias//", "alias/."] {
            let e = HeldDir::open(&d.join(name)).expect_err("a link is not held as a directory");
            assert_eq!(e.to_string(), "it is a symlink", "{name}");
        }
        assert!(HeldDir::open(Path::new(&format!("{}/", outside.display()))).is_ok());
        assert!(HeldDir::open(Path::new("/")).is_ok());

        let held = HeldDir::open(&v).unwrap();
        fs::rename(&v, d.join("moved")).unwrap();
        std::os::unix::fs::symlink(&outside, &v).unwrap();
        assert_eq!(held.entry(OsStr::new("obj")).unwrap(), Entry::Dir);
        let obj = held.fresh_subdir(OsStr::new("obj")).unwrap();
        assert_eq!(fs::read_to_string(outside.join("obj/precious")).unwrap(), "keep", "neither the swapped-in link nor the one in the tree was followed");
        assert!(fs::read_dir(d.join("moved/obj")).unwrap().next().is_none(), "the held directory's obj is empty and new");
        assert_eq!(obj.path(), v.join("obj"));

        fs::write(d.join("moved/stale.su"), "x").unwrap();
        assert!(held.names().unwrap().iter().any(|n| n == "stale.su"));
        held.unlink(OsStr::new("stale.su")).unwrap();
        assert_eq!(held.entry(OsStr::new("stale.su")).unwrap(), Entry::Absent);
        assert!(held.unlink(OsStr::new("obj")).is_err(), "unlink never removes a directory");
        let _ = fs::remove_dir_all(d);
    }

    /// A link a command makes after the anchor, at the directory or above
    /// it, is refused by name; links that were there before are followed;
    /// a directory removed and made again is found (review of 30e4bed).
    #[test]
    fn an_anchored_name_follows_only_the_links_that_were_there_before() {
        use std::os::unix::fs::symlink;
        let d = scratch("anchor");
        let (real, victim) = (d.join("real"), d.join("victim"));
        fs::create_dir_all(real.join("out/build")).unwrap();
        fs::create_dir_all(victim.join("build")).unwrap();
        symlink(&real, d.join("chosen")).unwrap();
        let name = d.join("chosen/out/build");
        let a = Anchor::new(&name).unwrap();
        let held = a.open().unwrap();
        assert!(a.leads_to(&held).is_ok());
        // removed and made again, the parent with it: the new one
        fs::remove_dir_all(real.join("out")).unwrap();
        fs::create_dir_all(real.join("out/build")).unwrap();
        let again = a.open().unwrap();
        assert!(!same_file(&again.file, &held.file), "the directory made again, not the one removed");
        assert_eq!(a.leads_to(&held).unwrap_err(), "another directory is there now");
        // a link put above it: refused by name, not followed
        fs::remove_dir_all(real.join("out")).unwrap();
        symlink(&victim, real.join("out")).unwrap();
        let e = a.open().unwrap_err();
        assert_eq!(symlink_at(&e), Some(d.join("chosen/out").as_path()), "{e}");
        assert!(a.leads_to(&again).unwrap_err().ends_with("chosen/out is a symlink"));
        // and at it
        fs::remove_file(real.join("out")).unwrap();
        fs::create_dir_all(real.join("out")).unwrap();
        symlink(victim.join("build"), real.join("out/build")).unwrap();
        assert_eq!(symlink_at(&a.open().unwrap_err()), Some(name.as_path()));
        // absent, and a file there
        fs::remove_file(real.join("out/build")).unwrap();
        assert_eq!(a.open().unwrap_err().kind(), std::io::ErrorKind::NotFound);
        fs::write(real.join("out/build"), "").unwrap();
        assert_eq!(a.open().unwrap_err().kind(), std::io::ErrorKind::NotADirectory);
        // nothing of it there when anchored: every part opened after
        let b = Anchor::new(&d.join("fresh/a/b")).unwrap();
        fs::create_dir_all(d.join("fresh/a/b")).unwrap();
        assert!(b.open().is_ok());
        fs::remove_dir_all(d.join("fresh")).unwrap();
        fs::create_dir_all(d.join("fresh")).unwrap();
        symlink(&victim, d.join("fresh/a")).unwrap();
        assert_eq!(symlink_at(&b.open().unwrap_err()), Some(d.join("fresh/a").as_path()));
        // relative to the working directory too
        let rel = Anchor::new(Path::new("no-such-dir-anchored/x")).unwrap();
        assert_eq!(rel.open().unwrap_err().kind(), std::io::ErrorKind::NotFound);
        // the root, which has no directory above it to hold
        assert!(Anchor::new(Path::new("/")).unwrap().open().is_ok());
    }

    /// `..` after a symlink names the parent of the link's target: refused
    /// wherever a directory is named, and `..` after a directory is not
    /// (review of 30e4bed).
    #[test]
    fn dotdot_after_a_symlink_is_refused() {
        use std::os::unix::fs::symlink;
        let d = scratch("dotdot");
        fs::create_dir_all(d.join("victim/inner")).unwrap();
        fs::create_dir_all(d.join("proj/sub")).unwrap();
        symlink(d.join("victim/inner"), d.join("proj/link")).unwrap();
        fs::create_dir_all(d.join("victim/inner/sub")).unwrap();
        for (name, link) in [
            ("proj/link/..", "proj/link"),
            ("proj/link/../x", "proj/link"),
            ("proj/sub/../link/../x", "proj/sub/../link"),
            // a directory inside the link's target between the link and the
            // `..`: still the target's, and its parent the target's parent
            ("proj/link/sub/..", "proj/link"),
            ("proj/link/sub/../..", "proj/link"),
        ] {
            let name = d.join(name);
            assert_eq!(link_before_dotdot(&name), Some(d.join(link)), "{}", name.display());
            for e in [Anchor::new(&name).unwrap_err(), HeldDir::open(&name).unwrap_err()] {
                assert!(e.to_string().starts_with("`..` after the symlink "), "{e}");
            }
        }
        for name in [d.join("proj/sub/.."), d.join("proj/sub/../sub")] {
            assert_eq!(link_before_dotdot(&name), None);
            assert!(HeldDir::open(&name).is_ok() && Anchor::new(&name).unwrap().open().is_ok(), "{}", name.display());
        }
    }

    /// A command started in a held directory runs in it, and writes a
    /// relative name in it, whatever its name leads to by then -- even when
    /// it is told to start by that name.
    #[test]
    fn a_command_started_in_a_held_directory_runs_there_whatever_its_name_leads_to() {
        let d = scratch("start-in");
        fs::create_dir_all(d.join("out")).unwrap();
        fs::create_dir_all(d.join("victim")).unwrap();
        let held = HeldDir::open(&d.join("out")).unwrap();
        fs::rename(d.join("out"), d.join("out.real")).unwrap();
        std::os::unix::fs::symlink(d.join("victim"), d.join("out")).unwrap();
        let mut c = std::process::Command::new("sh");
        c.args(["-c", "echo written > f"]).current_dir(d.join("out"));
        held.start_in(&mut c).unwrap();
        assert!(c.status().unwrap().success());
        assert_eq!(fs::read_to_string(d.join("out.real/f")).unwrap(), "written\n");
        assert!(!d.join("victim/f").exists());
        assert!(!held.has_file(std::ffi::OsStr::new("g")) && held.has_file(std::ffi::OsStr::new("f")));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn open_discovered_refuses_symlinks_and_hardlinks() {
        let d = scratch("open-disc");
        let reg = d.join("regular.txt");
        fs::write(&reg, b"ok").unwrap();
        assert!(open_discovered(&reg).is_ok(), "single-name regular file is allowed");

        let sym = d.join("sym.txt");
        std::os::unix::fs::symlink(&reg, &sym).unwrap();
        let sym_err = open_discovered(&sym).unwrap_err().to_string();
        assert!(sym_err.contains("symlink"), "{sym_err}");

        let hl = d.join("hard.txt");
        fs::hard_link(&reg, &hl).unwrap();
        let hl_err = open_discovered(&hl).unwrap_err().to_string();
        assert!(hl_err.contains("hard link"), "{hl_err}");
        let _ = fs::remove_dir_all(d);
    }
}
