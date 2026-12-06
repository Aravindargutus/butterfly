
review-eng/nc.o:	file format elf64-littleaarch64

SYMBOL TABLE:
0000000000000000 l    df *ABS*	0000000000000000 icf.9af2db6bafe3e62e-cgu.0
0000000000000000 l    d  .text._RNvCsdiMRoAT5ua0_3icf2a1	0000000000000000 .text._RNvCsdiMRoAT5ua0_3icf2a1
0000000000000000 l       .text._RNvCsdiMRoAT5ua0_3icf2a1	0000000000000000 $x
0000000000000000 l    d  .text._RNvCsdiMRoAT5ua0_3icf2a2	0000000000000000 .text._RNvCsdiMRoAT5ua0_3icf2a2
0000000000000000 l       .text._RNvCsdiMRoAT5ua0_3icf2a2	0000000000000000 $x
0000000000000000 l       .comment	0000000000000000 $d
0000000000000000 l       .eh_frame	0000000000000000 $d
0000000000000000 g     F .text._RNvCsdiMRoAT5ua0_3icf2a1	000000000000001c icf::a1
0000000000000000 g     F .text._RNvCsdiMRoAT5ua0_3icf2a2	000000000000001c icf::a2

Disassembly of section .text._RNvCsdiMRoAT5ua0_3icf2a1:

0000000000000000 <icf::a1>:
; icf::a2():
       0:      	ldr	w8, [x2]
       4:      	cmp	w1, #0xa
       8:      	ccmp	w0, #0x0, #0x4, lt
       c:      	sub	w9, w8, #0x7
      10:      	csinc	w8, w9, w8, le
      14:      	str	w8, [x2]
      18:      	ret

Disassembly of section .text._RNvCsdiMRoAT5ua0_3icf2a2:

0000000000000000 <icf::a2>:
       0:      	ldr	w8, [x2]
       4:      	cmp	w1, #0xa
       8:      	ccmp	w0, #0x0, #0x4, lt
       c:      	sub	w9, w8, #0x7
      10:      	csinc	w8, w9, w8, le
      14:      	str	w8, [x2]
      18:      	ret
