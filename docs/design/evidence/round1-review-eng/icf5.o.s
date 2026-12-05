
review-eng/icf5.o:	file format elf64-littleaarch64

SYMBOL TABLE:
0000000000000000 l    df *ABS*	0000000000000000 icf.9af2db6bafe3e62e-cgu.0
0000000000000000 l    d  .text._RNvCsdiMRoAT5ua0_3icf2a1	0000000000000000 .text._RNvCsdiMRoAT5ua0_3icf2a1
0000000000000000 l       .text._RNvCsdiMRoAT5ua0_3icf2a1	0000000000000000 $x
0000000000000000 l    d  .text._RNvCsdiMRoAT5ua0_3icf2a2	0000000000000000 .text._RNvCsdiMRoAT5ua0_3icf2a2
0000000000000000 l       .text._RNvCsdiMRoAT5ua0_3icf2a2	0000000000000000 $x
0000000000000000 l    d  .rodata.str1.1	0000000000000000 .rodata.str1.1
0000000000000000 l       .rodata.str1.1	0000000000000000 $d
0000000000000000 l    d  .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.1	0000000000000000 .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.1
0000000000000000 l       .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.1	0000000000000000 $d
0000000000000000 l    d  .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.2	0000000000000000 .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.2
0000000000000000 l       .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.2	0000000000000000 $d
0000000000000000 l    d  .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.3	0000000000000000 .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.3
0000000000000000 l       .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.3	0000000000000000 $d
0000000000000000 l    d  .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.4	0000000000000000 .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.4
0000000000000000 l       .rodata..Lanon.6197213f3fe8766a0cdf272d49a56fb4.4	0000000000000000 $d
0000000000000000 l    d  .debug_abbrev	0000000000000000 .debug_abbrev
0000000000000000 l       .debug_abbrev	0000000000000000 $d
0000000000000000 l    d  .debug_info	0000000000000000 .debug_info
0000000000000000 l       .debug_info	0000000000000000 $d
0000000000000000 l       .debug_aranges	0000000000000000 $d
0000000000000000 l    d  .debug_rnglists	0000000000000000 .debug_rnglists
0000000000000000 l       .debug_rnglists	0000000000000000 $d
0000000000000000 l    d  .debug_str_offsets	0000000000000000 .debug_str_offsets
0000000000000000 l       .debug_str_offsets	0000000000000000 $d
0000000000000000 l    d  .debug_str	0000000000000000 .debug_str
0000000000000000 l       .debug_str	0000000000000000 $d
0000000000000000 l    d  .debug_addr	0000000000000000 .debug_addr
0000000000000000 l       .debug_addr	0000000000000000 $d
0000000000000000 l       .debug_names	0000000000000000 $d
0000000000000000 l       .comment	0000000000000000 $d
0000000000000000 l       .eh_frame	0000000000000000 $d
0000000000000000 l    d  .debug_line	0000000000000000 .debug_line
0000000000000000 l       .debug_line	0000000000000000 $d
0000000000000000 l    d  .debug_line_str	0000000000000000 .debug_line_str
0000000000000000 l       .debug_line_str	0000000000000000 $d
0000000000000000 g     F .text._RNvCsdiMRoAT5ua0_3icf2a1	00000000000000b4 icf::a1
0000000000000000         *UND*	0000000000000000 core::panicking::panic_const::panic_const_sub_overflow
0000000000000000         *UND*	0000000000000000 core::panicking::panic_const::panic_const_add_overflow
0000000000000000 g     F .text._RNvCsdiMRoAT5ua0_3icf2a2	00000000000000b4 icf::a2

Disassembly of section .text._RNvCsdiMRoAT5ua0_3icf2a1:

0000000000000000 <icf::a1>:
; icf::a2():
; review-eng/icf.rs:2
       0:      	sub	sp, sp, #0x40
       4:      	str	x30, [sp, #0x30]
       8:      	str	x2, [sp, #0x10]
       c:      	str	w1, [sp, #0x1c]
      10:      	str	w0, [sp, #0x20]
      14:      	str	w1, [sp, #0x24]
      18:      	str	x2, [sp, #0x28]
      1c:      	subs	w8, w0, #0x0
      20:      	b.gt	0x44 <icf::a1+0x44>
      24:      	b	0x28 <icf::a1+0x28>
      28:      	ldr	x8, [sp, #0x10]
; review-eng/icf.rs:2
      2c:      	ldr	w8, [x8]
      30:      	subs	w9, w8, #0x7
      34:      	cset	w8, vs
      38:      	str	w9, [sp, #0xc]
      3c:      	tbnz	w8, #0x0, 0x80 <icf::a1+0x80>
      40:      	b	0x70 <icf::a1+0x70>
      44:      	ldr	w8, [sp, #0x1c]
; review-eng/icf.rs:2
      48:      	subs	w8, w8, #0x9
      4c:      	b.gt	0x28 <icf::a1+0x28>
      50:      	b	0x54 <icf::a1+0x54>
      54:      	ldr	x8, [sp, #0x10]
; review-eng/icf.rs:2
      58:      	ldr	w8, [x8]
      5c:      	adds	w9, w8, #0x1
      60:      	cset	w8, vs
      64:      	str	w9, [sp, #0x8]
      68:      	tbnz	w8, #0x0, 0xa8 <icf::a1+0xa8>
      6c:      	b	0x98 <icf::a1+0x98>
      70:      	ldr	w8, [sp, #0xc]
      74:      	ldr	x9, [sp, #0x10]
; review-eng/icf.rs:2
      78:      	str	w8, [x9]
      7c:      	b	0x8c <icf::a1+0x8c>
      80:      	adrp	x0, 0x0 <icf::a1>
      84:      	add	x0, x0, #0x0
      88:      	bl	0x88 <icf::a1+0x88>
      8c:      	ldr	x30, [sp, #0x30]
      90:      	add	sp, sp, #0x40
      94:      	ret
      98:      	ldr	w8, [sp, #0x8]
      9c:      	ldr	x9, [sp, #0x10]
; review-eng/icf.rs:2
      a0:      	str	w8, [x9]
      a4:      	b	0x8c <icf::a1+0x8c>
      a8:      	adrp	x0, 0x0 <icf::a1>
      ac:      	add	x0, x0, #0x0
      b0:      	bl	0xb0 <icf::a1+0xb0>

Disassembly of section .text._RNvCsdiMRoAT5ua0_3icf2a2:

0000000000000000 <icf::a2>:
; review-eng/icf.rs:3
       0:      	sub	sp, sp, #0x40
       4:      	str	x30, [sp, #0x30]
       8:      	str	x2, [sp, #0x10]
       c:      	str	w1, [sp, #0x1c]
      10:      	str	w0, [sp, #0x20]
      14:      	str	w1, [sp, #0x24]
      18:      	str	x2, [sp, #0x28]
      1c:      	subs	w8, w0, #0x0
      20:      	b.gt	0x44 <icf::a2+0x44>
      24:      	b	0x28 <icf::a2+0x28>
      28:      	ldr	x8, [sp, #0x10]
; review-eng/icf.rs:3
      2c:      	ldr	w8, [x8]
      30:      	subs	w9, w8, #0x7
      34:      	cset	w8, vs
      38:      	str	w9, [sp, #0xc]
      3c:      	tbnz	w8, #0x0, 0x80 <icf::a2+0x80>
      40:      	b	0x70 <icf::a2+0x70>
      44:      	ldr	w8, [sp, #0x1c]
; review-eng/icf.rs:3
      48:      	subs	w8, w8, #0x9
      4c:      	b.gt	0x28 <icf::a2+0x28>
      50:      	b	0x54 <icf::a2+0x54>
      54:      	ldr	x8, [sp, #0x10]
; review-eng/icf.rs:3
      58:      	ldr	w8, [x8]
      5c:      	adds	w9, w8, #0x1
      60:      	cset	w8, vs
      64:      	str	w9, [sp, #0x8]
      68:      	tbnz	w8, #0x0, 0xa8 <icf::a2+0xa8>
      6c:      	b	0x98 <icf::a2+0x98>
      70:      	ldr	w8, [sp, #0xc]
      74:      	ldr	x9, [sp, #0x10]
; review-eng/icf.rs:3
      78:      	str	w8, [x9]
      7c:      	b	0x8c <icf::a2+0x8c>
      80:      	adrp	x0, 0x0 <icf::a2>
      84:      	add	x0, x0, #0x0
      88:      	bl	0x88 <icf::a2+0x88>
      8c:      	ldr	x30, [sp, #0x30]
      90:      	add	sp, sp, #0x40
      94:      	ret
      98:      	ldr	w8, [sp, #0x8]
      9c:      	ldr	x9, [sp, #0x10]
; review-eng/icf.rs:3
      a0:      	str	w8, [x9]
      a4:      	b	0x8c <icf::a2+0x8c>
      a8:      	adrp	x0, 0x0 <icf::a2>
      ac:      	add	x0, x0, #0x0
      b0:      	bl	0xb0 <icf::a2+0xb0>
