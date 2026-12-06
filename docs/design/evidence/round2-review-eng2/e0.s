e0.o:	file format elf64-littleaarch64
Disassembly of section .text._RNvMNtCsfo0Ls1ZyrQZ_4core3f32f6is_nanCs7ZZVFMF5rKU_1e:
0000000000000000 <_RNvMNtCsfo0Ls1ZyrQZ_4core3f32f6is_nanCs7ZZVFMF5rKU_1e>:
       0:      	sub	sp, sp, #0x10
       4:      	str	s0, [sp, #0xc]
       8:      	fcmp	s0, s0
       c:      	cset	w0, ne
      10:      	add	sp, sp, #0x10
      14:      	ret
Disassembly of section .text._RNvMNtCsfo0Ls1ZyrQZ_4core6optionINtB2_6OptionmE7is_someCs7ZZVFMF5rKU_1e:
0000000000000000 <_RNvMNtCsfo0Ls1ZyrQZ_4core6optionINtB2_6OptionmE7is_someCs7ZZVFMF5rKU_1e>:
       0:      	sub	sp, sp, #0x10
       4:      	mov	x8, x0
       8:      	str	x8, [sp, #0x8]
       c:      	ldr	w8, [x0]
      10:      	subs	x8, x8, #0x1
      14:      	cset	w0, eq
      18:      	add	sp, sp, #0x10
      1c:      	ret
Disassembly of section .text._RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e:
0000000000000000 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e>:
       0:      	sub	sp, sp, #0x50
       4:      	str	x0, [sp, #0x8]
       8:      	mov	x8, x0
       c:      	str	x8, [sp, #0x28]
      10:      	mov	w8, #0x1                // =1
      14:      	str	x8, [sp, #0x30]
      18:      	str	x8, [sp, #0x38]
      1c:      	ldr	x8, [x0]
      20:      	str	x8, [sp, #0x10]
      24:      	str	x8, [sp, #0x40]
      28:      	ldr	x8, [x0, #0x8]
      2c:      	str	x8, [sp, #0x18]
      30:      	str	x8, [sp, #0x48]
      34:      	b	0x38 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x38>
      38:      	ldr	x8, [sp, #0x10]
      3c:      	ldr	x9, [sp, #0x18]
      40:      	subs	x8, x8, x9
      44:      	b.eq	0x60 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x60>
      48:      	b	0x4c <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x4c>
      4c:      	ldr	x9, [sp, #0x8]
      50:      	ldr	x8, [sp, #0x10]
      54:      	add	x8, x8, #0x4
      58:      	str	x8, [x9]
      5c:      	b	0x68 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x68>
      60:      	str	xzr, [sp, #0x20]
      64:      	b	0x80 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x80>
      68:      	ldr	x8, [sp, #0x10]
      6c:      	str	x8, [sp, #0x20]
      70:      	b	0x74 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x74>
      74:      	ldr	x0, [sp, #0x20]
      78:      	add	sp, sp, #0x50
      7c:      	ret
      80:      	b	0x74 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCs7ZZVFMF5rKU_1e+0x74>
Disassembly of section .text._RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCs7ZZVFMF5rKU_1e:
0000000000000000 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCs7ZZVFMF5rKU_1e>:
       0:      	sub	sp, sp, #0x50
       4:      	str	x0, [sp]
       8:      	str	x1, [sp, #0x8]
       c:      	str	x0, [sp, #0x18]
      10:      	str	x1, [sp, #0x20]
      14:      	str	x1, [sp, #0x28]
      18:      	str	x0, [sp, #0x30]
      1c:      	str	x1, [sp, #0x38]
      20:      	str	x0, [sp, #0x40]
      24:      	b	0x28 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCs7ZZVFMF5rKU_1e+0x28>
      28:      	ldr	x8, [sp]
      2c:      	ldr	x9, [sp, #0x8]
      30:      	str	x8, [sp, #0x48]
      34:      	add	x8, x8, x9, lsl #2
      38:      	str	x8, [sp, #0x10]
      3c:      	b	0x40 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCs7ZZVFMF5rKU_1e+0x40>
      40:      	ldr	x0, [sp]
      44:      	ldr	x1, [sp, #0x10]
      48:      	add	sp, sp, #0x50
      4c:      	ret
Disassembly of section .text.and4:
0000000000000000 <and4>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	str	w1, [sp, #0x4]
      10:      	str	w2, [sp, #0x8]
      14:      	str	w3, [sp, #0xc]
      18:      	str	w0, [sp, #0x10]
      1c:      	stur	w1, [x29, #-0xc]
      20:      	stur	w2, [x29, #-0x8]
      24:      	stur	w3, [x29, #-0x4]
      28:      	subs	w8, w0, #0x0
      2c:      	b.gt	0x40 <and4+0x40>
      30:      	b	0x34 <and4+0x34>
      34:      	ldp	x29, x30, [sp, #0x20]
      38:      	add	sp, sp, #0x30
      3c:      	ret
      40:      	ldr	w8, [sp, #0x4]
      44:      	subs	w8, w8, #0xa
      48:      	b.ge	0x34 <and4+0x34>
      4c:      	b	0x50 <and4+0x50>
      50:      	ldr	w8, [sp, #0x8]
      54:      	subs	w8, w8, #0x3
      58:      	b.eq	0x34 <and4+0x34>
      5c:      	b	0x60 <and4+0x60>
      60:      	ldr	w8, [sp, #0xc]
      64:      	subs	w8, w8, #0x7
      68:      	b.ne	0x34 <and4+0x34>
      6c:      	b	0x70 <and4+0x70>
      70:      	bl	0x70 <and4+0x70>
      74:      	b	0x34 <and4+0x34>
Disassembly of section .text.cse:
0000000000000000 <cse>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	w0, [sp]
      10:      	str	w1, [sp, #0x4]
      14:      	str	w0, [sp, #0x8]
      18:      	stur	w1, [x29, #-0x4]
      1c:      	subs	w8, w0, #0x0
      20:      	b.gt	0x38 <cse+0x38>
      24:      	b	0x28 <cse+0x28>
      28:      	ldr	w8, [sp]
      2c:      	subs	w8, w8, #0x0
      30:      	b.gt	0x60 <cse+0x60>
      34:      	b	0x50 <cse+0x50>
      38:      	ldr	w8, [sp, #0x4]
      3c:      	subs	w8, w8, #0x0
      40:      	b.le	0x28 <cse+0x28>
      44:      	b	0x48 <cse+0x48>
      48:      	bl	0x48 <cse+0x48>
      4c:      	b	0x28 <cse+0x28>
      50:      	ldr	w8, [sp, #0x4]
      54:      	subs	w8, w8, #0x2
      58:      	b.ne	0x6c <cse+0x6c>
      5c:      	b	0x60 <cse+0x60>
      60:      	mov	w0, #0x1                // =1
      64:      	bl	0x64 <cse+0x64>
      68:      	b	0x6c <cse+0x6c>
      6c:      	ldp	x29, x30, [sp, #0x10]
      70:      	add	sp, sp, #0x20
      74:      	ret
Disassembly of section .text.div:
0000000000000000 <div>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	w0, [sp, #0x8]
      10:      	stur	w0, [x29, #-0x4]
      14:      	cbnz	w0, 0x28 <div+0x28>
      18:      	b	0x1c <div+0x1c>
      1c:      	ldp	x29, x30, [sp, #0x10]
      20:      	add	sp, sp, #0x20
      24:      	ret
      28:      	ldr	w8, [sp, #0x8]
      2c:      	cbz	w8, 0x50 <div+0x50>
      30:      	b	0x34 <div+0x34>
      34:      	ldr	w8, [sp, #0x8]
      38:      	adds	w8, w8, #0x1
      3c:      	b.ne	0x5c <div+0x5c>
      40:      	b	0x44 <div+0x44>
      44:      	mov	w8, wzr
      48:      	tbnz	w8, #0x0, 0x74 <div+0x74>
      4c:      	b	0x5c <div+0x5c>
      50:      	adrp	x0, 0x0 <div>
      54:      	add	x0, x0, #0x0
      58:      	bl	0x58 <div+0x58>
      5c:      	ldr	w9, [sp, #0x8]
      60:      	mov	w8, #0x64               // =100
      64:      	sdiv	w8, w8, w9
      68:      	subs	w8, w8, #0x1
      6c:      	b.gt	0x80 <div+0x80>
      70:      	b	0x1c <div+0x1c>
      74:      	adrp	x0, 0x0 <div>
      78:      	add	x0, x0, #0x0
      7c:      	bl	0x7c <div+0x7c>
      80:      	bl	0x80 <div+0x80>
      84:      	b	0x1c <div+0x1c>
Disassembly of section .text.fl:
0000000000000000 <fl>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	s0, [sp, #0x4]
      10:      	str	s0, [sp, #0x8]
      14:      	stur	s1, [x29, #-0x4]
      18:      	fcmp	s0, s1
      1c:      	b.gt	0x34 <fl+0x34>
      20:      	b	0x24 <fl+0x24>
      24:      	ldr	s0, [sp, #0x4]
      28:      	bl	0x28 <fl+0x28>
      2c:      	tbz	w0, #0x0, 0x3c <fl+0x3c>
      30:      	b	0x34 <fl+0x34>
      34:      	bl	0x34 <fl+0x34>
      38:      	b	0x3c <fl+0x3c>
      3c:      	ldp	x29, x30, [sp, #0x10]
      40:      	add	sp, sp, #0x20
      44:      	ret
Disassembly of section .text.isso:
0000000000000000 <isso>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	mov	w8, w0
      10:      	str	w2, [sp]
      14:      	add	x0, sp, #0x4
      18:      	str	w8, [sp, #0x4]
      1c:      	str	w1, [sp, #0x8]
      20:      	stur	w2, [x29, #-0x4]
      24:      	bl	0x24 <isso+0x24>
      28:      	tbnz	w0, #0x0, 0x3c <isso+0x3c>
      2c:      	b	0x30 <isso+0x30>
      30:      	ldp	x29, x30, [sp, #0x10]
      34:      	add	sp, sp, #0x20
      38:      	ret
      3c:      	ldr	w8, [sp]
      40:      	subs	w8, w8, #0x3
      44:      	b.ls	0x30 <isso+0x30>
      48:      	b	0x4c <isso+0x4c>
      4c:      	bl	0x4c <isso+0x4c>
      50:      	b	0x30 <isso+0x30>
Disassembly of section .text.mixo:
0000000000000000 <mixo>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	str	w1, [sp, #0xc]
      10:      	str	w2, [sp, #0x10]
      14:      	stur	w0, [x29, #-0xc]
      18:      	stur	w1, [x29, #-0x8]
      1c:      	stur	w2, [x29, #-0x4]
      20:      	subs	w8, w0, #0x0
      24:      	b.gt	0x38 <mixo+0x38>
      28:      	b	0x2c <mixo+0x2c>
      2c:      	ldp	x29, x30, [sp, #0x20]
      30:      	add	sp, sp, #0x30
      34:      	ret
      38:      	ldr	w8, [sp, #0xc]
      3c:      	subs	w8, w8, #0xa
      40:      	b.lt	0x58 <mixo+0x58>
      44:      	b	0x48 <mixo+0x48>
      48:      	ldr	w8, [sp, #0x10]
      4c:      	subs	w8, w8, #0x3
      50:      	b.eq	0x2c <mixo+0x2c>
      54:      	b	0x58 <mixo+0x58>
      58:      	bl	0x58 <mixo+0x58>
      5c:      	b	0x2c <mixo+0x2c>
Disassembly of section .text.nb:
0000000000000000 <nb>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	str	d1, [sp, #0x8]
      10:      	str	d0, [sp, #0x10]
      14:      	stur	d1, [x29, #-0x8]
      18:      	fcmp	d0, d1
      1c:      	b.mi	0x38 <nb+0x38>
      20:      	b	0x24 <nb+0x24>
      24:      	ldr	d0, [sp, #0x8]
      28:      	fmov	d1, #1.00000000
      2c:      	fcmp	d0, d1
      30:      	b.gt	0x44 <nb+0x44>
      34:      	b	0x38 <nb+0x38>
      38:      	ldp	x29, x30, [sp, #0x20]
      3c:      	add	sp, sp, #0x30
      40:      	ret
      44:      	bl	0x44 <nb+0x44>
      48:      	b	0x38 <nb+0x38>
Disassembly of section .text.sign:
0000000000000000 <sign>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	w1, [sp, #0x4]
      10:      	str	w0, [sp, #0x8]
      14:      	stur	w1, [x29, #-0x4]
      18:      	tbnz	w0, #0x1f, 0x2c <sign+0x2c>
      1c:      	b	0x20 <sign+0x20>
      20:      	ldp	x29, x30, [sp, #0x10]
      24:      	add	sp, sp, #0x20
      28:      	ret
      2c:      	mov	w8, wzr
      30:      	tbz	w8, #0x0, 0x4c <sign+0x4c>
      34:      	b	0x38 <sign+0x38>
      38:      	ldr	w8, [sp, #0x4]
      3c:      	mov	w9, #-0x80000000        // =-2147483648
      40:      	subs	w8, w8, w9
      44:      	b.eq	0x68 <sign+0x68>
      48:      	b	0x4c <sign+0x4c>
      4c:      	ldr	w8, [sp, #0x4]
      50:      	mov	w10, #0x2               // =2
      54:      	sdiv	w9, w8, w10
      58:      	mul	w9, w9, w10
      5c:      	subs	w8, w8, w9
      60:      	cbz	w8, 0x74 <sign+0x74>
      64:      	b	0x20 <sign+0x20>
      68:      	adrp	x0, 0x0 <sign>
      6c:      	add	x0, x0, #0x0
      70:      	bl	0x70 <sign+0x70>
      74:      	bl	0x74 <sign+0x74>
      78:      	b	0x20 <sign+0x20>
Disassembly of section .text.two_cond:
0000000000000000 <two_cond>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp, #0x4]
       8:      	strb	w0, [sp, #0xe]
       c:      	strb	w1, [sp, #0xf]
      10:      	and	w8, w0, #0xff
      14:      	subs	w8, w8, #0x1
      18:      	b.eq	0x2c <two_cond+0x2c>
      1c:      	b	0x20 <two_cond+0x20>
      20:      	mov	w8, #0x5                // =5
      24:      	str	w8, [sp, #0x8]
      28:      	b	0x4c <two_cond+0x4c>
      2c:      	ldr	w8, [sp, #0x4]
      30:      	and	w8, w8, #0xff
      34:      	subs	w8, w8, #0x1
      38:      	b.ne	0x20 <two_cond+0x20>
      3c:      	b	0x40 <two_cond+0x40>
      40:      	mov	w8, #0x3                // =3
      44:      	str	w8, [sp, #0x8]
      48:      	b	0x4c <two_cond+0x4c>
      4c:      	ldr	w0, [sp, #0x8]
      50:      	add	sp, sp, #0x10
      54:      	ret
Disassembly of section .text.unsw:
0000000000000000 <unsw>:
       0:      	sub	sp, sp, #0x60
       4:      	stp	x29, x30, [sp, #0x50]
       8:      	add	x29, sp, #0x50
       c:      	str	w2, [sp, #0x14]
      10:      	mov	x8, x0
      14:      	stur	x8, [x29, #-0x18]
      18:      	stur	x1, [x29, #-0x10]
      1c:      	sturb	w2, [x29, #-0x5]
      20:      	str	xzr, [sp, #0x18]
      24:      	bl	0x24 <unsw+0x24>
      28:      	str	x0, [sp, #0x20]
      2c:      	str	x1, [sp, #0x28]
      30:      	b	0x34 <unsw+0x34>
      34:      	add	x0, sp, #0x20
      38:      	bl	0x38 <unsw+0x38>
      3c:      	stur	x0, [x29, #-0x20]
      40:      	ldur	x8, [x29, #-0x20]
      44:      	subs	x8, x8, #0x0
      48:      	cset	x8, ne
      4c:      	tbz	w8, #0x0, 0x70 <unsw+0x70>
      50:      	b	0x54 <unsw+0x54>
      54:      	ldr	w8, [sp, #0x14]
      58:      	ldur	x9, [x29, #-0x20]
      5c:      	ldr	w9, [x9]
      60:      	str	w9, [sp, #0x10]
      64:      	stur	w9, [x29, #-0x4]
      68:      	tbnz	w8, #0x0, 0x80 <unsw+0x80>
      6c:      	b	0x34 <unsw+0x34>
      70:      	ldr	x0, [sp, #0x18]
      74:      	ldp	x29, x30, [sp, #0x50]
      78:      	add	sp, sp, #0x60
      7c:      	ret
      80:      	ldr	w8, [sp, #0x10]
      84:      	subs	w8, w8, #0x0
      88:      	b.le	0x34 <unsw+0x34>
      8c:      	b	0x90 <unsw+0x90>
      90:      	bl	0x90 <unsw+0x90>
      94:      	ldr	x9, [sp, #0x18]
      98:      	add	x8, x9, #0x1
      9c:      	str	x8, [sp, #0x8]
      a0:      	subs	x8, x8, x9
      a4:      	b.lo	0xb8 <unsw+0xb8>
      a8:      	b	0xac <unsw+0xac>
      ac:      	ldr	x8, [sp, #0x8]
      b0:      	str	x8, [sp, #0x18]
      b4:      	b	0x34 <unsw+0x34>
      b8:      	adrp	x0, 0x0 <unsw>
      bc:      	add	x0, x0, #0x0
      c0:      	bl	0xc0 <unsw+0xc0>
Disassembly of section .text.unsw2:
0000000000000000 <unsw2>:
       0:      	sub	sp, sp, #0x50
       4:      	stp	x29, x30, [sp, #0x40]
       8:      	add	x29, sp, #0x40
       c:      	str	w2, [sp, #0xc]
      10:      	mov	x8, x0
      14:      	stur	x8, [x29, #-0x18]
      18:      	stur	x1, [x29, #-0x10]
      1c:      	stur	w2, [x29, #-0x8]
      20:      	bl	0x20 <unsw2+0x20>
      24:      	str	x0, [sp, #0x10]
      28:      	str	x1, [sp, #0x18]
      2c:      	b	0x30 <unsw2+0x30>
      30:      	add	x0, sp, #0x10
      34:      	bl	0x34 <unsw2+0x34>
      38:      	str	x0, [sp, #0x20]
      3c:      	ldr	x8, [sp, #0x20]
      40:      	subs	x8, x8, #0x0
      44:      	cset	x8, ne
      48:      	tbz	w8, #0x0, 0x70 <unsw2+0x70>
      4c:      	b	0x50 <unsw2+0x50>
      50:      	ldr	w8, [sp, #0xc]
      54:      	ldr	x9, [sp, #0x20]
      58:      	ldr	w9, [x9]
      5c:      	str	w9, [sp, #0x8]
      60:      	stur	w9, [x29, #-0x4]
      64:      	subs	w8, w8, #0x3
      68:      	b.gt	0x7c <unsw2+0x7c>
      6c:      	b	0x30 <unsw2+0x30>
      70:      	ldp	x29, x30, [sp, #0x40]
      74:      	add	sp, sp, #0x50
      78:      	ret
      7c:      	ldr	w8, [sp, #0x8]
      80:      	subs	w8, w8, #0x0
      84:      	b.le	0x30 <unsw2+0x30>
      88:      	b	0x8c <unsw2+0x8c>
      8c:      	ldr	w0, [sp, #0x8]
      90:      	bl	0x90 <unsw2+0x90>
      94:      	b	0x30 <unsw2+0x30>
Disassembly of section .text.whl:
0000000000000000 <whl>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	str	w1, [sp, #0xc]
      10:      	str	w2, [sp, #0x10]
      14:      	stur	w0, [x29, #-0xc]
      18:      	stur	w1, [x29, #-0x8]
      1c:      	stur	w2, [x29, #-0x4]
      20:      	b	0x24 <whl+0x24>
      24:      	ldr	w9, [sp, #0xc]
      28:      	ldur	w8, [x29, #-0xc]
      2c:      	subs	w8, w8, w9
      30:      	b.lo	0x48 <whl+0x48>
      34:      	b	0x38 <whl+0x38>
      38:      	ldur	w0, [x29, #-0xc]
      3c:      	ldp	x29, x30, [sp, #0x20]
      40:      	add	sp, sp, #0x30
      44:      	ret
      48:      	ldr	w8, [sp, #0x10]
      4c:      	subs	w8, w8, #0x5
      50:      	b.le	0x38 <whl+0x38>
      54:      	b	0x58 <whl+0x58>
      58:      	ldur	w9, [x29, #-0xc]
      5c:      	add	w8, w9, #0x1
      60:      	str	w8, [sp, #0x8]
      64:      	subs	w8, w8, w9
      68:      	b.lo	0x80 <whl+0x80>
      6c:      	b	0x70 <whl+0x70>
      70:      	ldr	w8, [sp, #0x8]
      74:      	stur	w8, [x29, #-0xc]
      78:      	bl	0x78 <whl+0x78>
      7c:      	b	0x24 <whl+0x24>
      80:      	adrp	x0, 0x0 <whl>
      84:      	add	x0, x0, #0x0
      88:      	bl	0x88 <whl+0x88>
