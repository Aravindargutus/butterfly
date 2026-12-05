
d2.o:	file format elf64-littleaarch64

Disassembly of section .text.and2:

0000000000000000 <and2>:
       0:      	cmp	w1, #0x0
       4:      	mov	w8, #0x7                // =7
       8:      	ccmp	w0, #0x0, #0x4, gt
       c:      	csinc	w0, w8, wzr, le
      10:      	ret

Disassembly of section .text.and3:

0000000000000000 <and3>:
       0:      	cmp	w2, #0x3
       4:      	mov	w8, #0x7                // =7
       8:      	ccmp	w1, #0x9, #0x0, ne
       c:      	ccmp	w0, #0x1, #0x8, le
      10:      	csinc	w0, w8, wzr, lt
      14:      	ret

Disassembly of section .text.bitt:

0000000000000000 <bitt>:
       0:      	cmp	w1, #0x0
       4:      	cset	w8, eq
       8:      	and	w0, w8, w0, lsr #2
       c:      	ret

Disassembly of section .text.bools:

0000000000000000 <bools>:
       0:      	orr	w8, w1, w2
       4:      	and	w0, w0, w8
       8:      	ret

Disassembly of section .text.boolsx:

0000000000000000 <boolsx>:
       0:      	eor	w8, w1, #0x1
       4:      	and	w0, w0, w8
       8:      	ret

Disassembly of section .text.calls:

0000000000000000 <calls>:
       0:      	stp	x29, x30, [sp, #-0x20]!
       4:      	str	x19, [sp, #0x10]
       8:      	mov	x29, sp
       c:      	mov	w19, w1
      10:      	bl	0x10 <calls+0x10>
      14:      	cbz	w0, 0x20 <calls+0x20>
      18:      	mov	w0, w19
      1c:      	bl	0x1c <calls+0x1c>
      20:      	ldr	x19, [sp, #0x10]
      24:      	ldp	x29, x30, [sp], #0x20
      28:      	ret

Disassembly of section .text.cmpeq:

0000000000000000 <cmpeq>:
       0:      	cmp	x0, x1
       4:      	ccmp	x1, x2, #0x0, eq
       8:      	cset	w0, eq
       c:      	ret

Disassembly of section .text.cnt:

0000000000000000 <cnt>:
       0:      	cbz	x1, 0x20 <cnt+0x20>
       4:      	lsl	x9, x1, #2
       8:      	sub	x8, x9, #0x4
       c:      	cmp	x8, #0x1c
      10:      	b.hs	0x2c <cnt+0x2c>
      14:      	mov	x8, xzr
      18:      	mov	x10, x0
      1c:      	b	0xd0 <cnt+0xd0>
      20:      	mov	x8, xzr
      24:      	mov	x0, x8
      28:      	ret
      2c:      	lsr	x8, x8, #2
      30:      	movi	v0.2d, #0000000000000000
      34:      	movi	v1.2d, #0xffffffffffffffff
      38:      	movi	v2.4s, #0x9
      3c:      	mov	w10, #0x1               // =1
      40:      	movi	v3.2d, #0000000000000000
      44:      	add	x8, x8, #0x1
      48:      	movi	v4.2d, #0000000000000000
      4c:      	movi	v5.2d, #0000000000000000
      50:      	and	x11, x8, #0x7ffffffffffffff8
      54:      	dup	v6.2d, x10
      58:      	add	x12, x0, #0x10
      5c:      	add	x10, x0, x11, lsl #2
      60:      	and	x13, x8, #0x7ffffffffffffff8
      64:      	ldp	q7, q16, [x12, #-0x10]
      68:      	subs	x13, x13, #0x8
      6c:      	add	x12, x12, #0x20
      70:      	add	v7.4s, v7.4s, v1.4s
      74:      	add	v16.4s, v16.4s, v1.4s
      78:      	cmhi	v7.4s, v2.4s, v7.4s
      7c:      	cmhi	v16.4s, v2.4s, v16.4s
      80:      	ushll2	v17.2d, v7.4s, #0x0
      84:      	ushll	v7.2d, v7.2s, #0x0
      88:      	ushll	v18.2d, v16.2s, #0x0
      8c:      	ushll2	v16.2d, v16.4s, #0x0
      90:      	and	v17.16b, v17.16b, v6.16b
      94:      	and	v7.16b, v7.16b, v6.16b
      98:      	and	v18.16b, v18.16b, v6.16b
      9c:      	and	v16.16b, v16.16b, v6.16b
      a0:      	add	v4.2d, v4.2d, v17.2d
      a4:      	add	v3.2d, v3.2d, v7.2d
      a8:      	add	v5.2d, v5.2d, v18.2d
      ac:      	add	v0.2d, v0.2d, v16.2d
      b0:      	b.ne	0x64 <cnt+0x64>
      b4:      	add	v1.2d, v5.2d, v3.2d
      b8:      	add	v0.2d, v0.2d, v4.2d
      bc:      	cmp	x8, x11
      c0:      	add	v0.2d, v1.2d, v0.2d
      c4:      	addp	d0, v0.2d
      c8:      	fmov	x8, d0
      cc:      	b.eq	0xec <cnt+0xec>
      d0:      	add	x9, x0, x9
      d4:      	ldr	w11, [x10], #0x4
      d8:      	sub	w11, w11, #0x1
      dc:      	cmp	w11, #0x9
      e0:      	cinc	x8, x8, lo
      e4:      	cmp	x10, x9
      e8:      	b.ne	0xd4 <cnt+0xd4>
      ec:      	mov	x0, x8
      f0:      	ret

Disassembly of section .text.eqor:

0000000000000000 <eqor>:
       0:      	cmp	w0, #0x3
       4:      	ccmp	w1, #0x3, #0x4, ne
       8:      	cset	w0, eq
       c:      	ret

Disassembly of section .text.eqs:

0000000000000000 <eqs>:
       0:      	orr	w8, w1, w0
       4:      	cmp	w8, #0x0
       8:      	cset	w0, eq
       c:      	ret

Disassembly of section .text.f64c:

0000000000000000 <f64c>:
       0:      	fcmp	d0, d1
       4:      	csel	w0, wzr, w0, hi
       8:      	ret

Disassembly of section .text.f64c2:

0000000000000000 <f64c2>:
       0:      	fcmp	d0, d1
       4:      	cset	w8, mi
       8:      	fcmp	d1, d2
       c:      	csel	w0, wzr, w8, pl
      10:      	ret

Disassembly of section .text.f64or:

0000000000000000 <f64or>:
       0:      	fcmp	d0, #0.0
       4:      	cset	w8, eq
       8:      	fcmp	d0, d1
       c:      	csinc	w0, w8, wzr, pl
      10:      	ret

Disassembly of section .text.guard:

0000000000000000 <guard>:
       0:      	and	w8, w2, w0
       4:      	cmp	w1, #0x3
       8:      	csel	w0, wzr, w8, le
       c:      	ret

Disassembly of section .text.ld:

0000000000000000 <ld>:
       0:      	ldr	w8, [x0]
       4:      	ldr	w9, [x0, #0xc]
       8:      	cmp	w8, #0x0
       c:      	ccmp	w9, #0x9, #0x0, gt
      10:      	cset	w0, lt
      14:      	ret

Disassembly of section .text.mix:

0000000000000000 <mix>:
       0:      	cmp	w0, #0x0
       4:      	b.le	0x20 <mix+0x20>
       8:      	cmp	w1, #0xa
       c:      	mov	w0, #0x1                // =1
      10:      	b.lt	0x1c <mix+0x1c>
      14:      	cmp	w2, #0x3
      18:      	b.ne	0x30 <mix+0x30>
      1c:      	ret
      20:      	cmp	w2, #0x3
      24:      	b.ne	0x30 <mix+0x30>
      28:      	mov	w0, #0x1                // =1
      2c:      	ret
      30:      	mov	w0, #0x7                // =7
      34:      	ret

Disassembly of section .text.mix2:

0000000000000000 <mix2>:
       0:      	cmp	w0, #0x0
       4:      	mov	w8, #0x7                // =7
       8:      	ccmp	w1, #0xa, #0x8, le
       c:      	cset	w9, lt
      10:      	cmp	w2, #0x3
      14:      	ccmp	w3, #0x5, #0x0, ne
      18:      	cset	w10, gt
      1c:      	tst	w9, w10
      20:      	csinc	w0, w8, wzr, eq
      24:      	ret

Disassembly of section .text.mn:

0000000000000000 <mn>:
       0:      	cmn	w0, #0x5
       4:      	ccmn	w1, #0x1, #0x0, gt
       8:      	cset	w0, eq
       c:      	ret

Disassembly of section .text.neg:

0000000000000000 <neg>:
       0:      	cmp	w0, #0x1
       4:      	ccmp	w1, #0x4, #0x4, lt
       8:      	cset	w0, ne
       c:      	ret

Disassembly of section .text.opt:

0000000000000000 <opt>:
       0:      	cmp	w0, #0x0
       4:      	csel	w0, wzr, w2, eq
       8:      	ret

Disassembly of section .text.opt2:

0000000000000000 <opt2>:
       0:      	cmp	w0, #0x0
       4:      	ccmp	w2, #0x3, #0x0, ne
       8:      	cset	w0, hi
       c:      	ret

Disassembly of section .text.or2:

0000000000000000 <or2>:
       0:      	cmp	w1, #0x0
       4:      	mov	w8, #0x7                // =7
       8:      	ccmp	w0, #0x0, #0x0, le
       c:      	csinc	w0, w8, wzr, le
      10:      	ret

Disassembly of section .text.or3:

0000000000000000 <or3>:
       0:      	cmp	w2, #0x3
       4:      	mov	w8, #0x7                // =7
       8:      	ccmp	w1, #0x9, #0x4, eq
       c:      	ccmp	w0, #0x1, #0x0, gt
      10:      	csinc	w0, w8, wzr, lt
      14:      	ret

Disassembly of section .text.ranges:

0000000000000000 <ranges>:
       0:      	sub	w8, w0, #0xa
       4:      	cmp	w8, #0xb
       8:      	cset	w0, lo
       c:      	ret

Disassembly of section .text.sel:

0000000000000000 <sel>:
       0:      	cmp	w1, #0x0
       4:      	ccmp	w0, #0x0, #0x4, gt
       8:      	csel	w0, w2, w3, gt
       c:      	ret

Disassembly of section .text.spill:

0000000000000000 <spill>:
       0:      	stp	x29, x30, [sp, #-0x20]!
       4:      	stp	x20, x19, [sp, #0x10]
       8:      	mov	x29, sp
       c:      	mov	w19, w1
      10:      	mov	w20, w0
      14:      	bl	0x14 <spill+0x14>
      18:      	cmp	w19, #0x0
      1c:      	mov	w8, #0x7                // =7
      20:      	ccmp	w20, #0x0, #0x4, gt
      24:      	csinc	w0, w8, wzr, le
      28:      	ldp	x20, x19, [sp, #0x10]
      2c:      	ldp	x29, x30, [sp], #0x20
      30:      	ret

Disassembly of section .text.two:

0000000000000000 <two>:
       0:      	tbz	w0, #0x0, 0x1c <two+0x1c>
       4:      	tbz	w1, #0x0, 0x18 <two+0x18>
       8:      	stp	x29, x30, [sp, #-0x10]!
       c:      	mov	x29, sp
      10:      	bl	0x10 <two+0x10>
      14:      	ldp	x29, x30, [sp], #0x10
      18:      	b	0x18 <two+0x18>
      1c:      	ret

Disassembly of section .text.u128c:

0000000000000000 <u128c>:
       0:      	mov	w8, #0x3e8              // =1000
       4:      	cmp	x8, x0
       8:      	ngcs	xzr, x1
       c:      	csel	w0, wzr, w2, hs
      10:      	ret

Disassembly of section .text.val:

0000000000000000 <val>:
       0:      	cmp	w0, #0x0
       4:      	ccmp	w1, #0xa, #0x0, gt
       8:      	cset	w0, lt
       c:      	ret

Disassembly of section .text.valor:

0000000000000000 <valor>:
       0:      	cmp	w0, #0x0
       4:      	ccmp	w1, #0xa, #0x8, le
       8:      	cset	w0, lt
       c:      	ret

Disassembly of section .text.wh:

0000000000000000 <wh>:
       0:      	cbz	x1, 0x28 <wh+0x28>
       4:      	mov	x8, x0
       8:      	mov	x0, xzr
       c:      	ldrb	w9, [x8, x0]
      10:      	cbz	w9, 0x2c <wh+0x2c>
      14:      	add	x0, x0, #0x1
      18:      	cmp	x1, x0
      1c:      	b.ne	0xc <wh+0xc>
      20:      	mov	x0, x1
      24:      	ret
      28:      	mov	x0, xzr
      2c:      	ret

Disassembly of section .text.wh2:

0000000000000000 <wh2>:
       0:      	mov	x8, x0
       4:      	mov	w0, wzr
       8:      	cbz	x1, 0x38 <wh2+0x38>
       c:      	cmp	w2, #0x1
      10:      	b.lt	0x38 <wh2+0x38>
      14:      	mov	w0, wzr
      18:      	mov	w9, #0x1                // =1
      1c:      	ldr	w10, [x8], #0x4
      20:      	cmp	x9, x1
      24:      	add	w0, w10, w0
      28:      	b.hs	0x38 <wh2+0x38>
      2c:      	cmp	w0, w2
      30:      	add	x9, x9, #0x1
      34:      	b.lt	0x1c <wh2+0x1c>
      38:      	ret

Disassembly of section .text.xorish:

0000000000000000 <xorish>:
       0:      	cmp	w2, #0x0
       4:      	orr	w8, w0, w1
       8:      	cset	w9, gt
       c:      	tst	w8, w9
      10:      	mov	w8, #0x9                // =9
      14:      	mov	w9, #0x5                // =5
      18:      	csel	w0, w9, w8, ne
      1c:      	ret
