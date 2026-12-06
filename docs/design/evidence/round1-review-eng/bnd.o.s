
review-eng/bnd.o:	file format elf64-littleaarch64

SYMBOL TABLE:
0000000000000000 l    df *ABS*	0000000000000000 bnd.14a37d37d4613a47-cgu.0
0000000000000000 l    d  .text.monarch_test_boundary	0000000000000000 .text.monarch_test_boundary
0000000000000000 l       .text.monarch_test_boundary	0000000000000000 $x
0000000000000000 l    d  .text.run	0000000000000000 .text.run
0000000000000000 l       .text.run	0000000000000000 $x
0000000000000000 l    d  .rodata.str1.1	0000000000000000 .rodata.str1.1
0000000000000000 l       .rodata.str1.1	0000000000000000 $d
0000000000000000 l    d  .rodata..Lanon.e4a8bfc8eaee502aaa43ca54abcf5c64.1	0000000000000000 .rodata..Lanon.e4a8bfc8eaee502aaa43ca54abcf5c64.1
0000000000000000 l       .rodata..Lanon.e4a8bfc8eaee502aaa43ca54abcf5c64.1	0000000000000000 $d
0000000000000000 l       .comment	0000000000000000 $d
0000000000000000 l       .eh_frame	0000000000000000 $d
0000000000000000 g     F .text.monarch_test_boundary	0000000000000004 monarch_test_boundary
0000000000000000 g     F .text.run	000000000000006c run
0000000000000000         *UND*	0000000000000000 core::panicking::panic_bounds_check
0000000000000000 g     F .text.monarch_test_boundary	0000000000000004 other_noop

Disassembly of section .text.monarch_test_boundary:

0000000000000000 <other_noop>:
; run():
       0:      	ret

Disassembly of section .text.run:

0000000000000000 <run>:
       0:      	stp	x30, x23, [sp, #-0x30]!
       4:      	stp	x22, x21, [sp, #0x10]
       8:      	stp	x20, x19, [sp, #0x20]
       c:      	cbz	x1, 0x48 <run+0x48>
      10:      	lsl	x22, x1, #3
      14:      	mov	x19, x3
      18:      	mov	x20, x2
      1c:      	mov	x21, x0
      20:      	mov	x23, xzr
      24:      	ldr	x8, [x21, x23, lsl #3]
      28:      	blr	x8
      2c:      	cmp	x19, x23
      30:      	b.eq	0x58 <run+0x58>
      34:      	add	x8, x23, #0x1
      38:      	subs	x22, x22, #0x8
      3c:      	strb	w0, [x20, x23]
      40:      	mov	x23, x8
      44:      	b.ne	0x24 <run+0x24>
      48:      	ldp	x20, x19, [sp, #0x20]
      4c:      	ldp	x22, x21, [sp, #0x10]
      50:      	ldp	x30, x23, [sp], #0x30
      54:      	ret
      58:      	adrp	x2, 0x0 <run>
      5c:      	add	x2, x2, #0x0
      60:      	mov	x0, x19
      64:      	mov	x1, x19
      68:      	bl	0x68 <run+0x68>
