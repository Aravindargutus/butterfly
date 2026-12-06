// SPDX-License-Identifier: MIT OR Apache-2.0
//! Two objects compile the same decision. Only the location of file 2 in
//! the cold object's DWARF 4 program changes across the supported images.
//!
//! `decl_relied` and `decl_inert` (review of 8c0fbef, A8.6): the cold
//! function starts with a `nop` the line table places on line 0, and the
//! rest of its code is placed in library.rs. In `decl_relied` its
//! declaration names a file the table does not hold (as in `bad_decl`), so
//! only an exclusion of that `nop` (its start) lets the inventory accept
//! it: the declaration path alone relies on the exclusion. In `decl_inert`
//! the declaration names library.rs, and the same exclusion is not needed.
#![no_std]

core::arch::global_asm!(
    r#"
    .text
    .if {hot}
        .global sign_hot
        .type sign_hot,%function
    sign_hot:
    .else
        .global sign_cold
        .type sign_cold,%function
    sign_cold:
    .endif
.Lbegin:
    .if {lead_nop}
    nop
    .endif
    cmp w0,#0
    b.lt 1f
    mov w0,#0
    ret
1:  mov w0,#1
    ret
.Lend:
    .if {hot}
        .size sign_hot,.Lend-.Lbegin
    .else
        .size sign_cold,.Lend-.Lbegin
    .endif

    .section .debug_abbrev,"",@progbits
.Labbrev:
    // Compile unit with stmt_list. Subprogram with name, decl_file,
    // decl_line, low_pc and high_pc.
    .byte 1,0x11,1,0x10,0x17
    .if {rooted}
        .byte 0x1b,0x08             // DW_AT_comp_dir, DW_FORM_string
    .endif
    .byte 0,0
    .byte 2,0x2e,0,0x03,0x08,0x3a,{decl_form},0x3b,0x0b,0x11,0x01,0x12,0x06,0,0,0
    .section .debug_info,"",@progbits
    .long .Lcu_end-.Lcu
.Lcu:
    .short 4
    .long .Labbrev
    .byte 8,1
    .long .Lline
    .if {rooted}
        .asciz "/fixture"
    .endif
    .byte 2
    .asciz "sign"
    .if {bad_form}
        .asciz "invalid"            // decl_file requires a file index
    .else
        .byte {decl_file}
    .endif
    .byte 9
    .quad .Lbegin
    .long .Lend-.Lbegin
    .byte 0
.Lcu_end:

    .macro source_file
    .if {bad_dir}
        .asciz "signs.rs"
        .byte 1,0,0                 // nonexistent directory 1
    .elseif {vendor}
        .asciz "/vendor/signs.rs"
        .byte 0,0,0
    .elseif {relative}
        .asciz "signs.rs"
        .byte 0,0,0
    .else
        .asciz "/fixture/signs.rs"
        .byte 0,0,0
    .endif
    .endm
    .macro define_file
    .byte 0
    .uleb128 3f-2f
2:  .byte 3                         // DW_LNE_define_file
    source_file
3:
    .endm
    .section .debug_line,"",@progbits
.Lline:
    .long .Lline_end-.Lbody
.Lbody:
    .short 4
    .long .Lprogram-.Lprologue
.Lprologue:
    .byte 1,1,1,-5,14,13
    .byte 0,1,1,1,1,0,0,0,1,0,0,1
    .byte 0                         // no include directories
    .asciz "/fixture/library.rs"     // file 1
    .byte 0,0,0
    .if {header}
        source_file                 // file 2 in the prologue
    .endif
    .byte 0
.Lprogram:
    .if {dynamic}
        define_file                 // file 2 before its first use
    .endif
    .byte 0,9,2                     // DW_LNE_set_address
    .quad .Lbegin
    .if {lead_nop}
    .byte 3,0x7f,1,2,4              // line 0 for the nop, then +4 bytes
    .endif
    .byte 4,{row_file},5,4,3,{line_delta},1 // file, column, advance line, copy
    .if {late}
        define_file                 // cannot repair the preceding row
    .endif
    .byte 2,8,3,{next_delta},5,1,1   // +8 bytes, advance line, column 1, copy
    .byte 2,16,0,1,1                // +16 bytes, end_sequence
    .if {decl_only}
        define_file                 // only the DIE refers to this entry
    .endif
.Lline_end:
    "#,
    hot = const cfg!(hot) as u8,
    header = const cfg!(header) as u8,
    dynamic = const cfg!(any(dynamic, bad_dir, vendor, vendor_zero, vendor_decl, relative, rooted)) as u8,
    late = const cfg!(late) as u8,
    bad_dir = const cfg!(bad_dir) as u8,
    decl_only = const cfg!(decl_only) as u8,
    lead_nop = const cfg!(any(decl_relied, decl_inert)) as u8,
    rooted = const cfg!(rooted) as u8,
    relative = const cfg!(any(relative, rooted)) as u8,
    vendor = const cfg!(any(vendor, vendor_zero, vendor_decl)) as u8,
    // signed LEB128 -1, +10 (from line 0) or +9
    line_delta = const if cfg!(vendor_zero) { 127 } else if cfg!(any(decl_relied, decl_inert)) { 10 } else { 9 },
    next_delta = const if cfg!(vendor_zero) { 0 } else { 2 },
    row_file = const if cfg!(any(bad_decl, decl_only, bad_form, vendor_decl, decl_relied, decl_inert)) { 1 } else { 2 },
    decl_file = const if cfg!(any(bad_row, decl_inert)) { 1 } else { 2 },
    decl_form = const if cfg!(bad_form) { 0x08 } else { 0x0b },
    bad_form = const cfg!(bad_form) as u8,
);
