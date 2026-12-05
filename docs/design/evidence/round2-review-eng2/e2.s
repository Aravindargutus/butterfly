e2.o:	file format elf64-littleaarch64
Disassembly of section .text.and4:
0000000000000000 <and4>:
       0:      	cmp	w0, #0x1
       4:      	b.lt	0x24 <and4+0x24>
       8:      	cmp	w1, #0x9
       c:      	b.gt	0x24 <and4+0x24>
      10:      	cmp	w2, #0x3
      14:      	b.eq	0x24 <and4+0x24>
      18:      	cmp	w3, #0x7
      1c:      	b.ne	0x24 <and4+0x24>
      20:      	b	0x20 <and4+0x20>
      24:      	ret
Disassembly of section .text.cse:
0000000000000000 <cse>:
       0:      	cmp	w0, #0x0
       4:      	b.le	0x28 <cse+0x28>
       8:      	cmp	w1, #0x0
       c:      	b.le	0x30 <cse+0x30>
      10:      	stp	x29, x30, [sp, #-0x10]!
      14:      	mov	x29, sp
      18:      	bl	0x18 <cse+0x18>
      1c:      	ldp	x29, x30, [sp], #0x10
      20:      	mov	w0, #0x1                // =1
      24:      	b	0x24 <cse+0x24>
      28:      	cmp	w1, #0x2
      2c:      	b.ne	0x38 <cse+0x38>
      30:      	mov	w0, #0x1                // =1
      34:      	b	0x34 <cse+0x34>
      38:      	ret
Disassembly of section .text.div:
0000000000000000 <div>:
       0:      	cbz	w0, 0x18 <div+0x18>
       4:      	mov	w8, #0x64               // =100
       8:      	sdiv	w8, w8, w0
       c:      	cmp	w8, #0x2
      10:      	b.lt	0x18 <div+0x18>
      14:      	b	0x14 <div+0x14>
      18:      	ret
Disassembly of section .text.fl:
0000000000000000 <fl>:
       0:      	fcmp	s0, s0
       4:      	b.vs	0x14 <fl+0x14>
       8:      	fcmp	s0, s1
       c:      	b.gt	0x14 <fl+0x14>
      10:      	ret
      14:      	b	0x14 <fl+0x14>
Disassembly of section .text.isso:
0000000000000000 <isso>:
       0:      	cbz	w0, 0x10 <isso+0x10>
       4:      	cmp	w2, #0x3
       8:      	b.ls	0x10 <isso+0x10>
       c:      	b	0xc <isso+0xc>
      10:      	ret
Disassembly of section .text.mixo:
0000000000000000 <mixo>:
       0:      	cmp	w0, #0x0
       4:      	b.le	0x18 <mixo+0x18>
       8:      	cmp	w1, #0xa
       c:      	b.lt	0x1c <mixo+0x1c>
      10:      	cmp	w2, #0x3
      14:      	b.ne	0x1c <mixo+0x1c>
      18:      	ret
      1c:      	b	0x1c <mixo+0x1c>
Disassembly of section .text.nb:
0000000000000000 <nb>:
       0:      	fcmp	d0, d1
       4:      	b.mi	0x18 <nb+0x18>
       8:      	fmov	d0, #1.00000000
       c:      	fcmp	d1, d0
      10:      	b.le	0x18 <nb+0x18>
      14:      	b	0x14 <nb+0x14>
      18:      	ret
Disassembly of section .text.sign:
0000000000000000 <sign>:
       0:      	tbz	w0, #0x1f, 0xc <sign+0xc>
       4:      	tbnz	w1, #0x0, 0xc <sign+0xc>
       8:      	b	0x8 <sign+0x8>
       c:      	ret
Disassembly of section .text.two_cond:
0000000000000000 <two_cond>:
       0:      	and	w9, w1, #0xff
       4:      	and	w10, w0, #0xff
       8:      	mov	w8, #0x5                // =5
       c:      	cmp	w9, #0x1
      10:      	mov	w9, #0x3                // =3
      14:      	ccmp	w10, #0x1, #0x0, eq
      18:      	csel	w0, w9, w8, eq
      1c:      	ret
Disassembly of section .text.unsw:
0000000000000000 <unsw>:
       0:      	stp	x29, x30, [sp, #-0x30]!
       4:      	stp	x22, x21, [sp, #0x10]
       8:      	stp	x20, x19, [sp, #0x20]
       c:      	mov	x29, sp
      10:      	cbz	x1, 0x4c <unsw+0x4c>
      14:      	lsl	x22, x1, #2
      18:      	mov	w19, w2
      1c:      	mov	x20, x0
      20:      	mov	x21, xzr
      24:      	b	0x30 <unsw+0x30>
      28:      	subs	x22, x22, #0x4
      2c:      	b.eq	0x50 <unsw+0x50>
      30:      	ldr	w8, [x20], #0x4
      34:      	cbz	w19, 0x28 <unsw+0x28>
      38:      	cmp	w8, #0x0
      3c:      	b.le	0x28 <unsw+0x28>
      40:      	bl	0x40 <unsw+0x40>
      44:      	add	x21, x21, #0x1
      48:      	b	0x28 <unsw+0x28>
      4c:      	mov	x21, xzr
      50:      	mov	x0, x21
      54:      	ldp	x20, x19, [sp, #0x20]
      58:      	ldp	x22, x21, [sp, #0x10]
      5c:      	ldp	x29, x30, [sp], #0x30
      60:      	ret
Disassembly of section .text.unsw2:
0000000000000000 <unsw2>:
       0:      	cbz	x1, 0x54 <unsw2+0x54>
       4:      	stp	x29, x30, [sp, #-0x30]!
       8:      	str	x21, [sp, #0x10]
       c:      	stp	x20, x19, [sp, #0x20]
      10:      	mov	x29, sp
      14:      	lsl	x21, x1, #2
      18:      	mov	w19, w2
      1c:      	mov	x20, x0
      20:      	b	0x2c <unsw2+0x2c>
      24:      	subs	x21, x21, #0x4
      28:      	b.eq	0x48 <unsw2+0x48>
      2c:      	ldr	w0, [x20], #0x4
      30:      	cmp	w19, #0x4
      34:      	b.lt	0x24 <unsw2+0x24>
      38:      	cmp	w0, #0x0
      3c:      	b.le	0x24 <unsw2+0x24>
      40:      	bl	0x40 <unsw2+0x40>
      44:      	b	0x24 <unsw2+0x24>
      48:      	ldp	x20, x19, [sp, #0x20]
      4c:      	ldr	x21, [sp, #0x10]
      50:      	ldp	x29, x30, [sp], #0x30
      54:      	ret
Disassembly of section .text.whl:
0000000000000000 <whl>:
       0:      	stp	x29, x30, [sp, #-0x20]!
       4:      	stp	x20, x19, [sp, #0x10]
       8:      	mov	x29, sp
       c:      	cmp	w2, #0x6
      10:      	mov	w19, w0
      14:      	b.lt	0x34 <whl+0x34>
      18:      	mov	w20, w1
      1c:      	cmp	w19, w20
      20:      	b.hs	0x34 <whl+0x34>
      24:      	add	w19, w19, #0x1
      28:      	bl	0x28 <whl+0x28>
      2c:      	cmp	w19, w20
      30:      	b.lo	0x24 <whl+0x24>
      34:      	mov	w0, w19
      38:      	ldp	x20, x19, [sp, #0x10]
      3c:      	ldp	x29, x30, [sp], #0x20
      40:      	ret
