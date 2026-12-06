
review-eng/g0.o:	file format elf64-littleaarch64

SYMBOL TABLE:
0000000000000000 l    df *ABS*	0000000000000000 g.cc589bf17c7e3e97-cgu.0
0000000000000000 l    d  .text._RNvCshxJeMAGBrBX_1g1g	0000000000000000 .text._RNvCshxJeMAGBrBX_1g1g
0000000000000000 l       .text._RNvCshxJeMAGBrBX_1g1g	0000000000000000 $x
0000000000000000 l    d  .debug_abbrev	0000000000000000 .debug_abbrev
0000000000000000 l       .debug_abbrev	0000000000000000 $d
0000000000000000 l    d  .debug_info	0000000000000000 .debug_info
0000000000000000 l       .debug_info	0000000000000000 $d
0000000000000000 l       .debug_aranges	0000000000000000 $d
0000000000000000 l    d  .debug_str	0000000000000000 .debug_str
0000000000000000 l       .debug_str	0000000000000000 $d
0000000000000000 l       .comment	0000000000000000 $d
0000000000000000 l       .eh_frame	0000000000000000 $d
0000000000000000 l    d  .debug_line	0000000000000000 .debug_line
0000000000000000 l       .debug_line	0000000000000000 $d
0000000000000000 g     F .text._RNvCshxJeMAGBrBX_1g1g	00000000000000a0 g::g

Disassembly of section .text._RNvCshxJeMAGBrBX_1g1g:

0000000000000000 <g::g>:
; g::g():
; review-eng/g.rs:2
       0:      	sub	sp, sp, #0x20
       4:      	str	w3, [sp]
       8:      	str	w1, [sp, #0x4]
       c:      	and	w8, w0, #0xff
      10:      	mov	w9, w2
      14:      	str	w9, [sp, #0x8]
      18:      	strb	w0, [sp, #0x10]
      1c:      	str	w1, [sp, #0x14]
      20:      	strb	w2, [sp, #0x1b]
      24:      	str	w3, [sp, #0x1c]
      28:      	subs	w8, w8, #0x1
      2c:      	b.ne	0x40 <g::g+0x40>
      30:      	b	0x34 <g::g+0x34>
      34:      	ldr	w8, [sp, #0x8]
; review-eng/g.rs:2
      38:      	tbnz	w8, #0x0, 0x50 <g::g+0x50>
      3c:      	b	0x40 <g::g+0x40>
      40:      	ldr	w8, [sp, #0x4]
; review-eng/g.rs:2
      44:      	subs	w8, w8, #0x7
      48:      	b.eq	0x6c <g::g+0x6c>
      4c:      	b	0x78 <g::g+0x78>
      50:      	ldr	w8, [sp]
; review-eng/g.rs:2
      54:      	subs	w8, w8, #0x4
      58:      	b.lt	0x40 <g::g+0x40>
      5c:      	b	0x60 <g::g+0x60>
      60:      	mov	w8, #0xa                // =10
; review-eng/g.rs:2
      64:      	str	w8, [sp, #0xc]
      68:      	b	0x94 <g::g+0x94>
      6c:      	ldr	w8, [sp, #0x8]
; review-eng/g.rs:2
      70:      	tbnz	w8, #0x0, 0x84 <g::g+0x84>
      74:      	b	0x78 <g::g+0x78>
      78:      	mov	w8, #0x14               // =20
; review-eng/g.rs:2
      7c:      	str	w8, [sp, #0xc]
      80:      	b	0x94 <g::g+0x94>
      84:      	ldr	w8, [sp]
; review-eng/g.rs:2
      88:      	subs	w8, w8, #0x3
      8c:      	b.gt	0x60 <g::g+0x60>
      90:      	b	0x78 <g::g+0x78>
      94:      	ldr	w0, [sp, #0xc]
      98:      	add	sp, sp, #0x20
      9c:      	ret
