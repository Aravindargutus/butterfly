// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Hand-written lowerings of one decision, `x < 0`, declared (by `.loc`) to
//! sit at line 10, columns 4-8 of a source called `signs.rs`, in a function
//! `sign` declared at line 9 (reviews of d5cef97). Each variant is built on
//! its own and linked into an image of cold.rs, which does not run it, or
//! (the `dispatch` variants) of entry.rs, which does. The mapper
//! must map the clean ones and refuse the rest.
//!
//! - always: `sign_hot`, the decision as `cmp; b.lt`: one copy.
//! - `--cfg pair`: `shared_sign`, a second copy whose `lsr` feeds only its
//!   own compare: two copies.
//! - `--cfg call`: as `pair`, but the `lsr` result survives a call in w9 (a
//!   caller-saved register the callee happens to preserve) and is stored.
//! - `--cfg flags`: as `pair`, but a `cset` after the branch reads the
//!   mapped compare's flags and its Boolean is stored.
//! - `--cfg line0` / `--cfg col0`: `sign_cold`, a branchless copy whose row
//!   has line 0, or line 10 with no column.
//! - `--cfg moved`: `sign_cold`, a branchless copy the rows place on line
//!   11, as an optimising compiler may. Only the debug information's list
//!   of the places `sign` was compiled into shows it.
//! - `--cfg split`: `sign_mid`, a copy followed, under a second symbol
//!   `sign_tail` in the same function, by a `cset` that reads its flags.
//! - `--cfg local` / `--cfg callee`: `sign_reuse`, a copy after which a
//!   `cset` reads the compare's flags again, reached by a call: to a label
//!   of the function itself, or to another function, `read_flags` (review of
//!   1d9a091).
//! - `--cfg inside` / `--cfg table`: as `local`, but the label is called
//!   indirectly: its address formed by `adr`, or loaded from a table in
//!   `.rodata` (review of 7367d6a).
//! - `--cfg kills` / `--cfg keeps`: `sign_kept`, whose compare keeps its
//!   result in w12, calls `leaf`, and then reads w12. In `kills`, `leaf`
//!   overwrites w12 on its way back, so that read is of another value; in
//!   `keeps` it does not.
//! - `--cfg caller`: `sign_user` calls `sign_hot` and then reads the flags
//!   it left.
//! - `--cfg veneer`: as `caller`, but `sign_user` sets the flags and
//!   reaches `sign_hot` through `tramp`, which jumps to it by `br`.
//! - `--cfg auth` / `--cfg authb`: `sign_auth`, whose compare keeps its
//!   result in x30 and which returns by `retaasppcr` / `retabsppcr`: the
//!   return reads x30.
//! - `--cfg skip`: `skip_in` branches to `sign_hot`'s conditional branch,
//!   past its compare. `--cfg peek`: `peek` only loads that instruction's
//!   word as data.
//! - `--cfg front` / `--cfg computed` / `--cfg data`: `dispatch(x, selector)`
//!   for the images of src/entry.rs, which are run. `front` branches to
//!   `sign_hot`; `data` first loads one of its words as data; `computed`
//!   compares the selector and enters at `sign_hot`'s conditional branch by
//!   a computed branch, so the branch decides on the selector's flags.
//!   `forged_ret` returns from `dispatch` to an address it formed itself,
//!   and `runtime_br` jumps into the middle of `sign_hot` through an
//!   address formed after a spill: the run is refused for each.
//! - `--cfg pkg_left` / `--cfg pkg_right` (instead of all the above): one
//!   copy in `sign_left` / `sign_right`. Both objects record the source as
//!   `src/guard.rs`; only their compilation directories differ. Their code
//!   is identical, so a linker folding identical code leaves one body with
//!   two sources.
//!
//! Each object carries a minimal DWARF 4 unit by hand: the unit, and one
//! `DW_TAG_subprogram` (name, file, line, address range) per function that
//! is an instance of `sign`. An object's assembly is one `global_asm!`
//! block, because separate blocks are not kept in source order.
#![no_std]
// Each build uses the macros of its own variant only.
#![allow(unused_macros)]

// The unit: abbreviations (1: unit with DW_AT_stmt_list and, with `$dir`,
// DW_AT_comp_dir; 2: subprogram with name, decl_file, decl_line, low_pc,
// high_pc), then the unit's own entry. The functions' entries follow.
macro_rules! unit {
    ($file:literal, $abbrev:literal, $dir:literal) => {
        concat!(
            ".file 1 \"", $file, "\"\n",
            ".section .debug_abbrev,\"\",@progbits\n",
            ".Lsigns_abbrev: .byte 1,0x11,1,0x10,0x17,", $abbrev, "0,0, 2,0x2e,0,0x03,0x08,0x3a,0x0b,0x3b,0x0b,0x11,0x01,0x12,0x06,0,0, 0\n",
            ".section .debug_info,\"\",@progbits\n",
            ".long .Lsigns_end-.Lsigns_start\n",
            ".Lsigns_start: .short 4\n",
            ".long .Lsigns_abbrev\n",
            ".byte 8,1\n",
            ".long .debug_line\n",
            $dir,
        )
    };
}
// The entry of one instance of `sign` (declared at line 9 of file 1).
macro_rules! instance {
    ($sym:literal) => {
        concat!(".section .debug_info,\"\",@progbits\n", ".byte 2\n", ".asciz \"sign\"\n", ".byte 1,9\n", ".quad ", $sym, "\n", ".long .L", $sym, "_end-", $sym, "\n")
    };
}
// The end of the unit's entries, and of the unit.
macro_rules! end {
    () => {
        ".section .debug_info,\"\",@progbits\n.byte 0\n.Lsigns_end:\n"
    };
}
// `x < 0` as `cmp; b.lt` at 10:4.
macro_rules! branchy {
    ($sym:literal) => {
        concat!(
            ".text\n",
            ".global ", $sym, "\n",
            ".type ", $sym, ",%function\n",
            $sym, ":\n",
            ".loc 1 10 4\n",
            "  cmp w0, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            "  ret\n",
            "2: mov w0, #1\n",
            "  ret\n",
            ".L", $sym, "_end:\n",
            ".size ", $sym, ",.-", $sym, "\n",
            instance!($sym),
        )
    };
}
// `shared_sign`: w9 = `x < 0` by `lsr` (or the caller's value when w2 is
// 0), then compared. `$tail` is what follows the outcome blocks.
macro_rules! shared_sign {
    ($tail:literal) => {
        concat!(
            ".text\n",
            ".global shared_sign\n",
            ".type shared_sign,%function\n",
            "shared_sign:\n",
            ".loc 1 9 1\n",
            "  stp x29, x30, [sp, #-16]!\n",
            "  mov w9, w1\n",
            "  cbz w2, 1f\n",
            ".loc 1 10 4\n",
            "  lsr w9, w0, #31\n",
            "1:\n",
            ".loc 1 10 4\n",
            "  cmp w9, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            "  b 3f\n",
            "2: mov w0, #1\n",
            "3:\n",
            ".loc 1 13 1\n",
            $tail,
            "  ldp x29, x30, [sp], #16\n",
            "  ret\n",
            ".Lshared_sign_end:\n",
            ".size shared_sign,.-shared_sign\n",
            ".global preserve_tmp\n",
            ".type preserve_tmp,%function\n",
            "preserve_tmp:\n",
            ".loc 1 14 1\n",
            "  ret\n",
            ".size preserve_tmp,.-preserve_tmp\n",
            instance!("shared_sign"),
        )
    };
}
// `sign_cold`: `x < 0` as a lone `lsr`, on the row `$loc`.
macro_rules! sign_cold {
    ($loc:literal) => {
        concat!(
            ".text\n",
            ".global sign_cold\n",
            ".type sign_cold,%function\n",
            "sign_cold:\n",
            $loc,
            "  lsr w0, w0, #31\n",
            ".loc 1 14 1\n",
            "  ret\n",
            ".Lsign_cold_end:\n",
            ".size sign_cold,.-sign_cold\n",
            instance!("sign_cold"),
        )
    };
}
// `sign_mid`: `cmp; b.lt`, both outcomes then running on into `sign_tail`,
// a label inside the same function.
macro_rules! sign_mid {
    () => {
        concat!(
            ".text\n",
            ".global sign_mid\n",
            ".type sign_mid,%function\n",
            "sign_mid:\n",
            ".loc 1 10 4\n",
            "  cmp w0, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            "  b sign_tail\n",
            "2: mov w0, #1\n",
            ".global sign_tail\n",
            "sign_tail:\n",
            ".loc 1 13 1\n",
            "  cset w10, lt\n",
            "  str w10, [x3]\n",
            "  ret\n",
            ".Lsign_mid_end:\n",
            ".size sign_mid,.-sign_mid\n",
            instance!("sign_mid"),
        )
    };
}
// `sign_reuse`: `cmp; b.lt`, then `$after` on both outcomes. `$inside`
// follows within the function, `$outside` after its end.
macro_rules! sign_reuse {
    ($after:literal, $inside:literal, $outside:literal) => {
        concat!(
            ".text\n",
            ".global sign_reuse\n",
            ".type sign_reuse,%function\n",
            "sign_reuse:\n",
            ".loc 1 9 1\n",
            "  mov x11, x30\n",
            ".loc 1 10 4\n",
            "  cmp w0, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            $after,
            "  mov x30, x11\n",
            "  ret\n",
            "2: mov w0, #1\n",
            $after,
            "  mov x30, x11\n",
            "  ret\n",
            $inside,
            ".Lsign_reuse_end:\n",
            ".size sign_reuse,.-sign_reuse\n",
            $outside,
            instance!("sign_reuse"),
        )
    };
}
// `sign_kept`: the compare's result kept in w12, read after a call to
// `leaf` on both outcomes.
macro_rules! sign_kept {
    () => {
        concat!(
            ".text\n",
            ".global sign_kept\n",
            ".type sign_kept,%function\n",
            "sign_kept:\n",
            ".loc 1 9 1\n",
            "  mov x11, x30\n",
            ".loc 1 10 4\n",
            "  subs w12, w0, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            "  bl leaf\n",
            "  mov w15, w12\n",
            "  mov x30, x11\n",
            "  ret\n",
            "2: mov w0, #1\n",
            "  bl leaf\n",
            "  mov w15, w12\n",
            "  mov x30, x11\n",
            "  ret\n",
            ".Lsign_kept_end:\n",
            ".size sign_kept,.-sign_kept\n",
            instance!("sign_kept"),
        )
    };
}
// `sign_auth`: the compare's result kept in x30, and the return `$ret`.
macro_rules! sign_auth {
    ($ret:literal) => {
        concat!(
            ".text\n",
            ".arch_extension pauth\n",
            ".arch_extension pauth-lr\n",
            ".global sign_auth\n",
            ".type sign_auth,%function\n",
            "sign_auth:\n",
            ".loc 1 10 4\n",
            "  subs w30, w0, #0\n",
            "  b.lt 2f\n",
            ".loc 1 12 1\n",
            "  mov w0, #0\n",
            $ret,
            "2: mov w0, #1\n",
            $ret,
            ".Lsign_auth_end:\n",
            ".size sign_auth,.-sign_auth\n",
            instance!("sign_auth"),
        )
    };
}
// A function of other source (line 15) with the body `$body`.
macro_rules! other {
    ($sym:literal, $body:literal) => {
        concat!(".text\n", ".global ", $sym, "\n", ".type ", $sym, ",%function\n", $sym, ":\n", ".loc 1 15 1\n", $body, ".size ", $sym, ",.-", $sym, "\n")
    };
}
macro_rules! object {
    ($($part:expr),*) => {
        core::arch::global_asm!(unit!("signs.rs", "", ""), branchy!("sign_hot"), $($part,)* end!());
    };
}

#[cfg(not(any(pair, call, flags, line0, col0, moved, split, local, inside, diamond, table, packed, kills, keeps, nested_kill, nested_keep, known_blr, runtime_blr, forged_ret, runtime_br, volume, callee, caller, veneer, auth, authb, skip, peek, front, computed, data, pkg_left, pkg_right)))]
object!();
#[cfg(local)]
object!(sign_reuse!("  bl 3f\n", "3: cset w10, lt\n  str w10, [x2]\n  ret\n", ""));
#[cfg(inside)]
object!(sign_reuse!("  adr x9, 3f\n  blr x9\n", "3: cset w10, lt\n  str w10, [x2]\n  ret\n", ""));
// Two incoming paths keep the very same page register.
#[cfg(diamond)]
object!(sign_reuse!(
    "  adrp x9, .Linner\n  cbz w0, 4f\n  nop\n4: add x9, x9, :lo12:.Linner\n  blr x9\n",
    ".Linner: cset w10, lt\n  str w10, [x2]\n  ret\n", ""
));
// An unaligned pointer in loaded data, also used to build the relocation fixture.
#[cfg(packed)]
object!(sign_reuse!(
    "  adrp x8, sign_table\n  add x8, x8, :lo12:sign_table\n  sub sp, sp, #16\n  .irp off,0,1,2,3,4,5,6,7\n  ldrb w9, [x8, #\\off]\n  strb w9, [sp, #\\off]\n  .endr\n  ldr x9, [sp], #16\n  blr x9\n",
    ".Linner: cset w10, lt\n  str w10, [x2]\n  ret\n",
    ".section .data.sign_table,\x22aw\x22\n.p2align 3\n.byte 0\nsign_table: .quad .Linner\n"
));
#[cfg(table)]
object!(sign_reuse!(
    "  adrp x9, sign_table\n  ldr x9, [x9, :lo12:sign_table]\n  blr x9\n",
    ".Lsign_inner: cset w10, lt\n  str w10, [x2]\n  ret\n",
    ".section .rodata.sign_table,\"a\"\n.p2align 3\nsign_table: .quad .Lsign_inner\n"
));
#[cfg(kills)]
object!(sign_kept!(), other!("leaf", "  mov w12, #17\n  ret\n"));
#[cfg(keeps)]
object!(sign_kept!(), other!("leaf", "  nop\n  ret\n"));
#[cfg(nested_kill)]
object!(sign_kept!(), other!("leaf", "  mov x13, x30\n  bl inner_leaf\n  mov x30, x13\n  ret\n"), other!("inner_leaf", "  mov w12, #17\n  ret\n"));
#[cfg(nested_keep)]
object!(sign_kept!(), other!("leaf", "  mov x13, x30\n  bl inner_leaf\n  mov x30, x13\n  ret\n"), other!("inner_leaf", "  cbz w0, 3f\n  mov w12, #17\n3: ret\n"));
#[cfg(callee)]
object!(sign_reuse!("  bl read_flags\n", "", ".global read_flags\n.type read_flags,%function\nread_flags:\n.loc 1 16 1\n  cset w10, lt\n  str w10, [x2]\n  ret\n.size read_flags,.-read_flags\n"));
#[cfg(caller)]
object!(other!("sign_user", "  mov x11, x30\n  bl sign_hot\n  cset w10, lt\n  str w10, [x2]\n  mov x30, x11\n  ret\n"));
#[cfg(veneer)]
object!(
    other!("sign_user", "  mov x11, x30\n  cmp w1, #0\n  bl tramp\n  cset w10, lt\n  str w10, [x2]\n  mov x30, x11\n  ret\n"),
    other!("tramp", "  adr x16, sign_hot\n  br x16\n")
);
#[cfg(auth)]
object!(sign_auth!("  retaasppcr x17\n"));
#[cfg(authb)]
object!(sign_auth!("  retabsppcr x17\n"));
#[cfg(skip)]
object!(other!("skip_in", "  cmp w1, #0\n  b sign_hot+4\n"));
#[cfg(peek)]
object!(other!("peek", "  adr x9, sign_hot+4\n  ldr w10, [x9]\n  ret\n"));
#[cfg(front)]
object!(other!("dispatch", "  b sign_hot\n"));
#[cfg(data)]
object!(other!("dispatch", "  adr x9, sign_hot+4\n  ldr w10, [x9]\n  b sign_hot\n"));
// Both callees enter sign_hot normally. The second dispatch reaches a
// private tail after a spill/reload and arithmetic; its BLR target is absent
// from the static set. Both firmware tests pass. Only the first dispatch calls an allowed target.
#[cfg(known_blr)]
object!(other!("dispatch", "  mov x11, x30\n  adr x9, sign_hot\n  blr x9\n  mov x30, x11\n  ret\n"));
#[cfg(runtime_blr)]
object!(other!("dispatch", "  mov x11, x30\n  adr x9, 3f\n  str x9, [sp, #-16]!\n  ldr x10, [sp], #16\n  add x10, x10, #4\n  blr x10\n  mov x30, x11\n  ret\n3: ret\n  b sign_hot\n"));
// A return to an address no call left behind, and an indirect jump to an
// address formed after a spill and reload: neither is where the mapper's
// analysis lets it go. Both firmware runs pass their tests.
#[cfg(forged_ret)]
object!(other!("dispatch", "  mov x11, x30\n  bl sign_hot\n  adr x30, 3f\n  ret\n3: mov x30, x11\n  ret\n"));
#[cfg(runtime_br)]
object!(other!(
    "dispatch",
    "  adr x9, sign_hot\n  str x9, [sp, #-16]!\n  ldr x10, [sp], #16\n  add x10, x10, #8\n  tbz w1, #31, 1f\n  add x10, x10, #8\n1: br x10\n"
));
// 10,000 traced returns before the decision, in each test.
#[cfg(volume)]
object!(
    other!("dispatch", "  mov x14, x30\n  mov w13, #10000\n1: bl volume_leaf\n  sub w13, w13, #1\n  cbnz w13, 1b\n  mov x30, x14\n  b sign_hot\n"),
    other!("volume_leaf", "  ret\n")
);
#[cfg(computed)]
object!(other!("dispatch", "  cmp w1, #0\n  adr x9, sign_hot\n  add x9, x9, #4\n  br x9\n"));
#[cfg(pair)]
object!(shared_sign!("  nop\n"));
#[cfg(call)]
object!(shared_sign!("  bl preserve_tmp\n  str w9, [x3]\n"));
#[cfg(flags)]
object!(shared_sign!("  cset w10, ne\n  str w10, [x3]\n"));
#[cfg(line0)]
object!(sign_cold!(".loc 1 0 0\n"));
#[cfg(col0)]
object!(sign_cold!(".loc 1 10\n"));
#[cfg(moved)]
object!(sign_cold!(".loc 1 11 1\n"));
#[cfg(split)]
object!(sign_mid!());
#[cfg(pkg_left)]
core::arch::global_asm!(unit!("src/guard.rs", "0x1b,0x08,", ".asciz \"/pkg/left\"\n"), branchy!("sign_left"), end!());
#[cfg(pkg_right)]
core::arch::global_asm!(unit!("src/guard.rs", "0x1b,0x08,", ".asciz \"/pkg/right\"\n"), branchy!("sign_right"), end!());
