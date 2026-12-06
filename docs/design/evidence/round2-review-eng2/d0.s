
d0.o:	file format elf64-littleaarch64

Disassembly of section .text._RNvMNtCsfo0Ls1ZyrQZ_4core6optionINtB2_6OptionmE7is_someCshsMJl1LzGRx_1d:

0000000000000000 <_RNvMNtCsfo0Ls1ZyrQZ_4core6optionINtB2_6OptionmE7is_someCshsMJl1LzGRx_1d>:
       0:      	sub	sp, sp, #0x10
       4:      	mov	x8, x0
       8:      	str	x8, [sp, #0x8]
       c:      	ldr	w8, [x0]
      10:      	subs	x8, x8, #0x1
      14:      	cset	w0, eq
      18:      	add	sp, sp, #0x10
      1c:      	ret

Disassembly of section .text._RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d:

0000000000000000 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d>:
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
      34:      	b	0x38 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x38>
      38:      	ldr	x8, [sp, #0x10]
      3c:      	ldr	x9, [sp, #0x18]
      40:      	subs	x8, x8, x9
      44:      	b.eq	0x60 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x60>
      48:      	b	0x4c <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x4c>
      4c:      	ldr	x9, [sp, #0x8]
      50:      	ldr	x8, [sp, #0x10]
      54:      	add	x8, x8, #0x4
      58:      	str	x8, [x9]
      5c:      	b	0x68 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x68>
      60:      	str	xzr, [sp, #0x20]
      64:      	b	0x80 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x80>
      68:      	ldr	x8, [sp, #0x10]
      6c:      	str	x8, [sp, #0x20]
      70:      	b	0x74 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x74>
      74:      	ldr	x0, [sp, #0x20]
      78:      	add	sp, sp, #0x50
      7c:      	ret
      80:      	b	0x74 <_RNvXs2J_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterINtB6_4IterlENtNtNtNtBa_4iter6traits8iterator8Iterator4nextCshsMJl1LzGRx_1d+0x74>

Disassembly of section .text._RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCshsMJl1LzGRx_1d:

0000000000000000 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCshsMJl1LzGRx_1d>:
       0:      	sub	sp, sp, #0x50
       4:      	str	x0, [sp]
       8:      	str	x1, [sp, #0x8]
       c:      	str	x0, [sp, #0x18]
      10:      	str	x1, [sp, #0x20]
      14:      	str	x1, [sp, #0x28]
      18:      	str	x0, [sp, #0x30]
      1c:      	str	x1, [sp, #0x38]
      20:      	str	x0, [sp, #0x40]
      24:      	b	0x28 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCshsMJl1LzGRx_1d+0x28>
      28:      	ldr	x8, [sp]
      2c:      	ldr	x9, [sp, #0x8]
      30:      	str	x8, [sp, #0x48]
      34:      	add	x8, x8, x9, lsl #2
      38:      	str	x8, [sp, #0x10]
      3c:      	b	0x40 <_RNvXs_NtNtCsfo0Ls1ZyrQZ_4core5slice4iterRSlNtNtNtNtB8_4iter6traits7collect12IntoIterator9into_iterCshsMJl1LzGRx_1d+0x40>
      40:      	ldr	x0, [sp]
      44:      	ldr	x1, [sp, #0x10]
      48:      	add	sp, sp, #0x50
      4c:      	ret

Disassembly of section .text.and2:

0000000000000000 <and2>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x0
      14:      	b.gt	0x28 <and2+0x28>
      18:      	b	0x1c <and2+0x1c>
      1c:      	mov	w8, #0x7                // =7
      20:      	str	w8, [sp, #0x4]
      24:      	b	0x44 <and2+0x44>
      28:      	ldr	w8, [sp]
      2c:      	subs	w8, w8, #0x0
      30:      	b.le	0x1c <and2+0x1c>
      34:      	b	0x38 <and2+0x38>
      38:      	mov	w8, #0x1                // =1
      3c:      	str	w8, [sp, #0x4]
      40:      	b	0x44 <and2+0x44>
      44:      	ldr	w0, [sp, #0x4]
      48:      	add	sp, sp, #0x10
      4c:      	ret

Disassembly of section .text.and3:

0000000000000000 <and3>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w1, [sp, #0x8]
       8:      	str	w2, [sp, #0xc]
       c:      	str	w0, [sp, #0x14]
      10:      	str	w1, [sp, #0x18]
      14:      	str	w2, [sp, #0x1c]
      18:      	subs	w8, w0, #0x0
      1c:      	b.gt	0x30 <and3+0x30>
      20:      	b	0x24 <and3+0x24>
      24:      	mov	w8, #0x7                // =7
      28:      	str	w8, [sp, #0x10]
      2c:      	b	0x5c <and3+0x5c>
      30:      	ldr	w8, [sp, #0x8]
      34:      	subs	w8, w8, #0xa
      38:      	b.ge	0x24 <and3+0x24>
      3c:      	b	0x40 <and3+0x40>
      40:      	ldr	w8, [sp, #0xc]
      44:      	subs	w8, w8, #0x3
      48:      	b.eq	0x24 <and3+0x24>
      4c:      	b	0x50 <and3+0x50>
      50:      	mov	w8, #0x1                // =1
      54:      	str	w8, [sp, #0x10]
      58:      	b	0x5c <and3+0x5c>
      5c:      	ldr	w0, [sp, #0x10]
      60:      	add	sp, sp, #0x20
      64:      	ret

Disassembly of section .text.bitt:

0000000000000000 <bitt>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	tbnz	w0, #0x2, 0x20 <bitt+0x20>
      14:      	b	0x18 <bitt+0x18>
      18:      	strb	wzr, [sp, #0x7]
      1c:      	b	0x34 <bitt+0x34>
      20:      	ldr	w8, [sp]
      24:      	subs	w8, w8, #0x0
      28:      	cset	w8, eq
      2c:      	strb	w8, [sp, #0x7]
      30:      	b	0x34 <bitt+0x34>
      34:      	ldrb	w8, [sp, #0x7]
      38:      	and	w0, w8, #0x1
      3c:      	add	sp, sp, #0x10
      40:      	ret

Disassembly of section .text.bools:

0000000000000000 <bools>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp, #0x4]
       8:      	str	w2, [sp, #0x8]
       c:      	strb	w0, [sp, #0xd]
      10:      	strb	w1, [sp, #0xe]
      14:      	strb	w2, [sp, #0xf]
      18:      	tbnz	w0, #0x0, 0x28 <bools+0x28>
      1c:      	b	0x20 <bools+0x20>
      20:      	strb	wzr, [sp, #0xc]
      24:      	b	0x34 <bools+0x34>
      28:      	ldr	w8, [sp, #0x4]
      2c:      	tbnz	w8, #0x0, 0x50 <bools+0x50>
      30:      	b	0x44 <bools+0x44>
      34:      	ldrb	w8, [sp, #0xc]
      38:      	and	w0, w8, #0x1
      3c:      	add	sp, sp, #0x10
      40:      	ret
      44:      	ldr	w8, [sp, #0x8]
      48:      	strb	w8, [sp, #0xc]
      4c:      	b	0x34 <bools+0x34>
      50:      	mov	w8, #0x1                // =1
      54:      	strb	w8, [sp, #0xc]
      58:      	b	0x34 <bools+0x34>

Disassembly of section .text.boolsx:

0000000000000000 <boolsx>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp, #0x8]
       8:      	strb	w0, [sp, #0xe]
       c:      	strb	w1, [sp, #0xf]
      10:      	tbnz	w0, #0x0, 0x20 <boolsx+0x20>
      14:      	b	0x18 <boolsx+0x18>
      18:      	strb	wzr, [sp, #0xd]
      1c:      	b	0x38 <boolsx+0x38>
      20:      	ldr	w8, [sp, #0x8]
      24:      	mov	w9, #0x1                // =1
      28:      	eor	w8, w8, #0x1
      2c:      	and	w8, w8, w9
      30:      	strb	w8, [sp, #0xd]
      34:      	b	0x38 <boolsx+0x38>
      38:      	ldrb	w8, [sp, #0xd]
      3c:      	and	w0, w8, #0x1
      40:      	add	sp, sp, #0x10
      44:      	ret

Disassembly of section .text.calls:

0000000000000000 <calls>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	w1, [sp]
      10:      	str	w0, [sp, #0x8]
      14:      	stur	w1, [x29, #-0x4]
      18:      	bl	0x18 <calls+0x18>
      1c:      	tbnz	w0, #0x0, 0x2c <calls+0x2c>
      20:      	b	0x24 <calls+0x24>
      24:      	str	wzr, [sp, #0x4]
      28:      	b	0x48 <calls+0x48>
      2c:      	ldr	w0, [sp]
      30:      	bl	0x30 <calls+0x30>
      34:      	tbz	w0, #0x0, 0x24 <calls+0x24>
      38:      	b	0x3c <calls+0x3c>
      3c:      	mov	w8, #0x1                // =1
      40:      	str	w8, [sp, #0x4]
      44:      	b	0x48 <calls+0x48>
      48:      	ldr	w0, [sp, #0x4]
      4c:      	ldp	x29, x30, [sp, #0x10]
      50:      	add	sp, sp, #0x20
      54:      	ret

Disassembly of section .text.cmpeq:

0000000000000000 <cmpeq>:
       0:      	sub	sp, sp, #0x30
       4:      	str	x1, [sp]
       8:      	str	x2, [sp, #0x8]
       c:      	str	x0, [sp, #0x18]
      10:      	str	x1, [sp, #0x20]
      14:      	str	x2, [sp, #0x28]
      18:      	subs	x8, x0, x1
      1c:      	b.eq	0x2c <cmpeq+0x2c>
      20:      	b	0x24 <cmpeq+0x24>
      24:      	strb	wzr, [sp, #0x17]
      28:      	b	0x44 <cmpeq+0x44>
      2c:      	ldr	x8, [sp]
      30:      	ldr	x9, [sp, #0x8]
      34:      	subs	x8, x8, x9
      38:      	cset	w8, eq
      3c:      	strb	w8, [sp, #0x17]
      40:      	b	0x44 <cmpeq+0x44>
      44:      	ldrb	w8, [sp, #0x17]
      48:      	and	w0, w8, #0x1
      4c:      	add	sp, sp, #0x30
      50:      	ret

Disassembly of section .text.cnt:

0000000000000000 <cnt>:
       0:      	sub	sp, sp, #0x60
       4:      	stp	x29, x30, [sp, #0x50]
       8:      	add	x29, sp, #0x50
       c:      	mov	x8, x0
      10:      	stur	x8, [x29, #-0x18]
      14:      	stur	x1, [x29, #-0x10]
      18:      	str	xzr, [sp, #0x18]
      1c:      	bl	0x1c <cnt+0x1c>
      20:      	str	x0, [sp, #0x20]
      24:      	str	x1, [sp, #0x28]
      28:      	b	0x2c <cnt+0x2c>
      2c:      	add	x0, sp, #0x20
      30:      	bl	0x30 <cnt+0x30>
      34:      	stur	x0, [x29, #-0x20]
      38:      	ldur	x8, [x29, #-0x20]
      3c:      	subs	x8, x8, #0x0
      40:      	cset	x8, ne
      44:      	tbz	w8, #0x0, 0x68 <cnt+0x68>
      48:      	b	0x4c <cnt+0x4c>
      4c:      	ldur	x8, [x29, #-0x20]
      50:      	ldr	w8, [x8]
      54:      	str	w8, [sp, #0x14]
      58:      	stur	w8, [x29, #-0x4]
      5c:      	subs	w8, w8, #0x0
      60:      	b.gt	0x78 <cnt+0x78>
      64:      	b	0x2c <cnt+0x2c>
      68:      	ldr	x0, [sp, #0x18]
      6c:      	ldp	x29, x30, [sp, #0x50]
      70:      	add	sp, sp, #0x60
      74:      	ret
      78:      	ldr	w8, [sp, #0x14]
      7c:      	subs	w8, w8, #0xa
      80:      	b.ge	0x2c <cnt+0x2c>
      84:      	b	0x88 <cnt+0x88>
      88:      	ldr	x9, [sp, #0x18]
      8c:      	add	x8, x9, #0x1
      90:      	str	x8, [sp, #0x8]
      94:      	subs	x8, x8, x9
      98:      	b.lo	0xac <cnt+0xac>
      9c:      	b	0xa0 <cnt+0xa0>
      a0:      	ldr	x8, [sp, #0x8]
      a4:      	str	x8, [sp, #0x18]
      a8:      	b	0x2c <cnt+0x2c>
      ac:      	adrp	x0, 0x0 <cnt>
      b0:      	add	x0, x0, #0x0
      b4:      	bl	0xb4 <cnt+0xb4>

Disassembly of section .text.eqor:

0000000000000000 <eqor>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x3
      14:      	b.eq	0x30 <eqor+0x30>
      18:      	b	0x1c <eqor+0x1c>
      1c:      	ldr	w8, [sp]
      20:      	subs	w8, w8, #0x3
      24:      	cset	w8, eq
      28:      	strb	w8, [sp, #0x7]
      2c:      	b	0x3c <eqor+0x3c>
      30:      	mov	w8, #0x1                // =1
      34:      	strb	w8, [sp, #0x7]
      38:      	b	0x3c <eqor+0x3c>
      3c:      	ldrb	w8, [sp, #0x7]
      40:      	and	w0, w8, #0x1
      44:      	add	sp, sp, #0x10
      48:      	ret

Disassembly of section .text.eqs:

0000000000000000 <eqs>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	cbz	w0, 0x20 <eqs+0x20>
      14:      	b	0x18 <eqs+0x18>
      18:      	strb	wzr, [sp, #0x7]
      1c:      	b	0x34 <eqs+0x34>
      20:      	ldr	w8, [sp]
      24:      	subs	w8, w8, #0x0
      28:      	cset	w8, eq
      2c:      	strb	w8, [sp, #0x7]
      30:      	b	0x34 <eqs+0x34>
      34:      	ldrb	w8, [sp, #0x7]
      38:      	and	w0, w8, #0x1
      3c:      	add	sp, sp, #0x10
      40:      	ret

Disassembly of section .text.f64c:

0000000000000000 <f64c>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w0, [sp]
       8:      	str	d0, [sp, #0x8]
       c:      	str	d1, [sp, #0x10]
      10:      	strb	w0, [sp, #0x1f]
      14:      	fcmp	d0, d1
      18:      	b.ls	0x28 <f64c+0x28>
      1c:      	b	0x20 <f64c+0x20>
      20:      	strb	wzr, [sp, #0x7]
      24:      	b	0x34 <f64c+0x34>
      28:      	ldr	w8, [sp]
      2c:      	strb	w8, [sp, #0x7]
      30:      	b	0x34 <f64c+0x34>
      34:      	ldrb	w8, [sp, #0x7]
      38:      	and	w0, w8, #0x1
      3c:      	add	sp, sp, #0x20
      40:      	ret

Disassembly of section .text.f64c2:

0000000000000000 <f64c2>:
       0:      	sub	sp, sp, #0x30
       4:      	str	d1, [sp]
       8:      	str	d2, [sp, #0x8]
       c:      	str	d0, [sp, #0x18]
      10:      	str	d1, [sp, #0x20]
      14:      	str	d2, [sp, #0x28]
      18:      	fcmp	d0, d1
      1c:      	b.mi	0x2c <f64c2+0x2c>
      20:      	b	0x24 <f64c2+0x24>
      24:      	strb	wzr, [sp, #0x17]
      28:      	b	0x44 <f64c2+0x44>
      2c:      	ldr	d0, [sp]
      30:      	ldr	d1, [sp, #0x8]
      34:      	fcmp	d0, d1
      38:      	cset	w8, mi
      3c:      	strb	w8, [sp, #0x17]
      40:      	b	0x44 <f64c2+0x44>
      44:      	ldrb	w8, [sp, #0x17]
      48:      	and	w0, w8, #0x1
      4c:      	add	sp, sp, #0x30
      50:      	ret

Disassembly of section .text.f64or:

0000000000000000 <f64or>:
       0:      	sub	sp, sp, #0x20
       4:      	str	d0, [sp]
       8:      	str	d0, [sp, #0x10]
       c:      	str	d1, [sp, #0x18]
      10:      	fcmp	d0, d1
      14:      	b.mi	0x30 <f64or+0x30>
      18:      	b	0x1c <f64or+0x1c>
      1c:      	ldr	d0, [sp]
      20:      	fcmp	d0, #0.0
      24:      	cset	w8, eq
      28:      	strb	w8, [sp, #0xf]
      2c:      	b	0x3c <f64or+0x3c>
      30:      	mov	w8, #0x1                // =1
      34:      	strb	w8, [sp, #0xf]
      38:      	b	0x3c <f64or+0x3c>
      3c:      	ldrb	w8, [sp, #0xf]
      40:      	and	w0, w8, #0x1
      44:      	add	sp, sp, #0x20
      48:      	ret

Disassembly of section .text.guard:

0000000000000000 <guard>:
       0:      	sub	sp, sp, #0x30
       4:      	str	w2, [sp, #0xc]
       8:      	str	w0, [sp, #0x10]
       c:      	str	w1, [sp, #0x14]
      10:      	strb	w2, [sp, #0x1f]
      14:      	ldr	w8, [sp, #0x10]
      18:      	mov	w0, w8
      1c:      	mov	w8, w0
      20:      	tbz	w8, #0x0, 0x40 <guard+0x40>
      24:      	b	0x28 <guard+0x28>
      28:      	ldr	w8, [sp, #0xc]
      2c:      	add	x9, sp, #0x10
      30:      	add	x9, x9, #0x4
      34:      	str	x9, [sp, #0x20]
      38:      	tbnz	w8, #0x0, 0x48 <guard+0x48>
      3c:      	b	0x40 <guard+0x40>
      40:      	str	wzr, [sp, #0x18]
      44:      	b	0x6c <guard+0x6c>
      48:      	ldr	w8, [sp, #0x14]
      4c:      	subs	w8, w8, #0x3
      50:      	b.le	0x40 <guard+0x40>
      54:      	b	0x58 <guard+0x58>
      58:      	ldr	w8, [sp, #0x14]
      5c:      	str	w8, [sp, #0x2c]
      60:      	mov	w8, #0x1                // =1
      64:      	str	w8, [sp, #0x18]
      68:      	b	0x6c <guard+0x6c>
      6c:      	ldr	w0, [sp, #0x18]
      70:      	add	sp, sp, #0x30
      74:      	ret

Disassembly of section .text.ld:

0000000000000000 <ld>:
       0:      	sub	sp, sp, #0x20
       4:      	str	x0, [sp]
       8:      	mov	x8, x0
       c:      	str	x8, [sp, #0x10]
      10:      	str	x1, [sp, #0x18]
      14:      	ldr	w8, [x0]
      18:      	subs	w8, w8, #0x0
      1c:      	b.gt	0x2c <ld+0x2c>
      20:      	b	0x24 <ld+0x24>
      24:      	strb	wzr, [sp, #0xf]
      28:      	b	0x44 <ld+0x44>
      2c:      	ldr	x8, [sp]
      30:      	ldr	w8, [x8, #0xc]
      34:      	subs	w8, w8, #0x9
      38:      	cset	w8, lt
      3c:      	strb	w8, [sp, #0xf]
      40:      	b	0x44 <ld+0x44>
      44:      	ldrb	w8, [sp, #0xf]
      48:      	and	w0, w8, #0x1
      4c:      	add	sp, sp, #0x20
      50:      	ret

Disassembly of section .text.mix:

0000000000000000 <mix>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w1, [sp, #0x8]
       8:      	str	w2, [sp, #0xc]
       c:      	str	w0, [sp, #0x14]
      10:      	str	w1, [sp, #0x18]
      14:      	str	w2, [sp, #0x1c]
      18:      	subs	w8, w0, #0x0
      1c:      	b.gt	0x34 <mix+0x34>
      20:      	b	0x24 <mix+0x24>
      24:      	ldr	w8, [sp, #0xc]
      28:      	subs	w8, w8, #0x3
      2c:      	b.eq	0x44 <mix+0x44>
      30:      	b	0x50 <mix+0x50>
      34:      	ldr	w8, [sp, #0x8]
      38:      	subs	w8, w8, #0xa
      3c:      	b.ge	0x24 <mix+0x24>
      40:      	b	0x44 <mix+0x44>
      44:      	mov	w8, #0x1                // =1
      48:      	str	w8, [sp, #0x10]
      4c:      	b	0x5c <mix+0x5c>
      50:      	mov	w8, #0x7                // =7
      54:      	str	w8, [sp, #0x10]
      58:      	b	0x5c <mix+0x5c>
      5c:      	ldr	w0, [sp, #0x10]
      60:      	add	sp, sp, #0x20
      64:      	ret

Disassembly of section .text.mix2:

0000000000000000 <mix2>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w1, [sp]
       8:      	str	w2, [sp, #0x4]
       c:      	str	w3, [sp, #0x8]
      10:      	str	w0, [sp, #0x10]
      14:      	str	w1, [sp, #0x14]
      18:      	str	w2, [sp, #0x18]
      1c:      	str	w3, [sp, #0x1c]
      20:      	subs	w8, w0, #0x0
      24:      	b.gt	0x3c <mix2+0x3c>
      28:      	b	0x2c <mix2+0x2c>
      2c:      	ldr	w8, [sp]
      30:      	subs	w8, w8, #0xa
      34:      	b.ge	0x4c <mix2+0x4c>
      38:      	b	0x3c <mix2+0x3c>
      3c:      	ldr	w8, [sp, #0x4]
      40:      	subs	w8, w8, #0x3
      44:      	b.eq	0x68 <mix2+0x68>
      48:      	b	0x58 <mix2+0x58>
      4c:      	mov	w8, #0x7                // =7
      50:      	str	w8, [sp, #0xc]
      54:      	b	0x74 <mix2+0x74>
      58:      	ldr	w8, [sp, #0x8]
      5c:      	subs	w8, w8, #0x5
      60:      	b.le	0x4c <mix2+0x4c>
      64:      	b	0x68 <mix2+0x68>
      68:      	mov	w8, #0x1                // =1
      6c:      	str	w8, [sp, #0xc]
      70:      	b	0x74 <mix2+0x74>
      74:      	ldr	w0, [sp, #0xc]
      78:      	add	sp, sp, #0x20
      7c:      	ret

Disassembly of section .text.mn:

0000000000000000 <mn>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	adds	w8, w0, #0x5
      14:      	b.gt	0x24 <mn+0x24>
      18:      	b	0x1c <mn+0x1c>
      1c:      	strb	wzr, [sp, #0x7]
      20:      	b	0x38 <mn+0x38>
      24:      	ldr	w8, [sp]
      28:      	adds	w8, w8, #0x1
      2c:      	cset	w8, eq
      30:      	strb	w8, [sp, #0x7]
      34:      	b	0x38 <mn+0x38>
      38:      	ldrb	w8, [sp, #0x7]
      3c:      	and	w0, w8, #0x1
      40:      	add	sp, sp, #0x10
      44:      	ret

Disassembly of section .text.neg:

0000000000000000 <neg>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x0
      14:      	b.gt	0x30 <neg+0x30>
      18:      	b	0x1c <neg+0x1c>
      1c:      	ldr	w8, [sp]
      20:      	subs	w8, w8, #0x4
      24:      	cset	w8, ne
      28:      	strb	w8, [sp, #0x7]
      2c:      	b	0x38 <neg+0x38>
      30:      	strb	wzr, [sp, #0x7]
      34:      	b	0x38 <neg+0x38>
      38:      	ldrb	w8, [sp, #0x7]
      3c:      	and	w0, w8, #0x1
      40:      	add	sp, sp, #0x10
      44:      	ret

Disassembly of section .text.opt:

0000000000000000 <opt>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	mov	w8, w0
      10:      	str	w2, [sp]
      14:      	add	x0, sp, #0x4
      18:      	str	w8, [sp, #0x4]
      1c:      	str	w1, [sp, #0x8]
      20:      	sturb	w2, [x29, #-0x1]
      24:      	bl	0x24 <opt+0x24>
      28:      	tbnz	w0, #0x0, 0x38 <opt+0x38>
      2c:      	b	0x30 <opt+0x30>
      30:      	sturb	wzr, [x29, #-0x2]
      34:      	b	0x44 <opt+0x44>
      38:      	ldr	w8, [sp]
      3c:      	sturb	w8, [x29, #-0x2]
      40:      	b	0x44 <opt+0x44>
      44:      	ldurb	w8, [x29, #-0x2]
      48:      	and	w0, w8, #0x1
      4c:      	ldp	x29, x30, [sp, #0x10]
      50:      	add	sp, sp, #0x20
      54:      	ret

Disassembly of section .text.opt2:

0000000000000000 <opt2>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	mov	w8, w0
      10:      	str	w2, [sp, #0xc]
      14:      	add	x0, sp, #0x10
      18:      	str	w8, [sp, #0x10]
      1c:      	str	w1, [sp, #0x14]
      20:      	stur	w2, [x29, #-0x4]
      24:      	bl	0x24 <opt2+0x24>
      28:      	tbnz	w0, #0x0, 0x38 <opt2+0x38>
      2c:      	b	0x30 <opt2+0x30>
      30:      	sturb	wzr, [x29, #-0x5]
      34:      	b	0x4c <opt2+0x4c>
      38:      	ldr	w8, [sp, #0xc]
      3c:      	subs	w8, w8, #0x3
      40:      	cset	w8, hi
      44:      	sturb	w8, [x29, #-0x5]
      48:      	b	0x4c <opt2+0x4c>
      4c:      	ldurb	w8, [x29, #-0x5]
      50:      	and	w0, w8, #0x1
      54:      	ldp	x29, x30, [sp, #0x20]
      58:      	add	sp, sp, #0x30
      5c:      	ret

Disassembly of section .text.or2:

0000000000000000 <or2>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x0
      14:      	b.gt	0x2c <or2+0x2c>
      18:      	b	0x1c <or2+0x1c>
      1c:      	ldr	w8, [sp]
      20:      	subs	w8, w8, #0x0
      24:      	b.le	0x38 <or2+0x38>
      28:      	b	0x2c <or2+0x2c>
      2c:      	mov	w8, #0x1                // =1
      30:      	str	w8, [sp, #0x4]
      34:      	b	0x44 <or2+0x44>
      38:      	mov	w8, #0x7                // =7
      3c:      	str	w8, [sp, #0x4]
      40:      	b	0x44 <or2+0x44>
      44:      	ldr	w0, [sp, #0x4]
      48:      	add	sp, sp, #0x10
      4c:      	ret

Disassembly of section .text.or3:

0000000000000000 <or3>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w1, [sp, #0x8]
       8:      	str	w2, [sp, #0xc]
       c:      	str	w0, [sp, #0x14]
      10:      	str	w1, [sp, #0x18]
      14:      	str	w2, [sp, #0x1c]
      18:      	subs	w8, w0, #0x0
      1c:      	b.gt	0x34 <or3+0x34>
      20:      	b	0x24 <or3+0x24>
      24:      	ldr	w8, [sp, #0x8]
      28:      	subs	w8, w8, #0xa
      2c:      	b.ge	0x40 <or3+0x40>
      30:      	b	0x34 <or3+0x34>
      34:      	mov	w8, #0x1                // =1
      38:      	str	w8, [sp, #0x10]
      3c:      	b	0x5c <or3+0x5c>
      40:      	ldr	w8, [sp, #0xc]
      44:      	subs	w8, w8, #0x3
      48:      	b.ne	0x34 <or3+0x34>
      4c:      	b	0x50 <or3+0x50>
      50:      	mov	w8, #0x7                // =7
      54:      	str	w8, [sp, #0x10]
      58:      	b	0x5c <or3+0x5c>
      5c:      	ldr	w0, [sp, #0x10]
      60:      	add	sp, sp, #0x20
      64:      	ret

Disassembly of section .text.ranges:

0000000000000000 <ranges>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w0, [sp, #0x4]
       8:      	str	w0, [sp, #0xc]
       c:      	subs	w8, w0, #0xa
      10:      	b.hs	0x20 <ranges+0x20>
      14:      	b	0x18 <ranges+0x18>
      18:      	strb	wzr, [sp, #0xb]
      1c:      	b	0x34 <ranges+0x34>
      20:      	ldr	w8, [sp, #0x4]
      24:      	subs	w8, w8, #0x14
      28:      	cset	w8, ls
      2c:      	strb	w8, [sp, #0xb]
      30:      	b	0x34 <ranges+0x34>
      34:      	ldrb	w8, [sp, #0xb]
      38:      	and	w0, w8, #0x1
      3c:      	add	sp, sp, #0x10
      40:      	ret

Disassembly of section .text.sel:

0000000000000000 <sel>:
       0:      	sub	sp, sp, #0x30
       4:      	str	w1, [sp, #0xc]
       8:      	str	w2, [sp, #0x10]
       c:      	str	w3, [sp, #0x14]
      10:      	str	w0, [sp, #0x20]
      14:      	str	w1, [sp, #0x24]
      18:      	str	w2, [sp, #0x28]
      1c:      	str	w3, [sp, #0x2c]
      20:      	subs	w8, w0, #0x0
      24:      	b.gt	0x34 <sel+0x34>
      28:      	b	0x2c <sel+0x2c>
      2c:      	strb	wzr, [sp, #0x1f]
      30:      	b	0x48 <sel+0x48>
      34:      	ldr	w8, [sp, #0xc]
      38:      	subs	w8, w8, #0x0
      3c:      	cset	w8, gt
      40:      	strb	w8, [sp, #0x1f]
      44:      	b	0x48 <sel+0x48>
      48:      	ldrb	w8, [sp, #0x1f]
      4c:      	tbnz	w8, #0x0, 0x60 <sel+0x60>
      50:      	b	0x54 <sel+0x54>
      54:      	ldr	w8, [sp, #0x14]
      58:      	str	w8, [sp, #0x18]
      5c:      	b	0x6c <sel+0x6c>
      60:      	ldr	w8, [sp, #0x10]
      64:      	str	w8, [sp, #0x18]
      68:      	b	0x6c <sel+0x6c>
      6c:      	ldr	w0, [sp, #0x18]
      70:      	add	sp, sp, #0x30
      74:      	ret

Disassembly of section .text.spill:

0000000000000000 <spill>:
       0:      	sub	sp, sp, #0x30
       4:      	stp	x29, x30, [sp, #0x20]
       8:      	add	x29, sp, #0x20
       c:      	str	w0, [sp, #0xc]
      10:      	str	w1, [sp, #0x8]
      14:      	stur	w0, [x29, #-0xc]
      18:      	stur	w1, [x29, #-0x8]
      1c:      	subs	w8, w0, #0x0
      20:      	cset	w8, gt
      24:      	sturb	w8, [x29, #-0x1]
      28:      	bl	0x28 <spill+0x28>
      2c:      	ldr	w0, [sp, #0xc]
      30:      	subs	w8, w0, #0x0
      34:      	b.gt	0x48 <spill+0x48>
      38:      	b	0x3c <spill+0x3c>
      3c:      	mov	w8, #0x7                // =7
      40:      	str	w8, [sp, #0x10]
      44:      	b	0x64 <spill+0x64>
      48:      	ldr	w8, [sp, #0x8]
      4c:      	subs	w8, w8, #0x0
      50:      	b.le	0x3c <spill+0x3c>
      54:      	b	0x58 <spill+0x58>
      58:      	mov	w8, #0x1                // =1
      5c:      	str	w8, [sp, #0x10]
      60:      	b	0x64 <spill+0x64>
      64:      	ldr	w0, [sp, #0x10]
      68:      	ldp	x29, x30, [sp, #0x20]
      6c:      	add	sp, sp, #0x30
      70:      	ret

Disassembly of section .text.two:

0000000000000000 <two>:
       0:      	sub	sp, sp, #0x20
       4:      	stp	x29, x30, [sp, #0x10]
       8:      	add	x29, sp, #0x10
       c:      	str	w0, [sp, #0x4]
      10:      	str	w1, [sp, #0x8]
      14:      	sturb	w0, [x29, #-0x2]
      18:      	sturb	w1, [x29, #-0x1]
      1c:      	tbnz	w0, #0x0, 0x30 <two+0x30>
      20:      	b	0x24 <two+0x24>
      24:      	ldr	w8, [sp, #0x4]
      28:      	tbnz	w8, #0x0, 0x50 <two+0x50>
      2c:      	b	0x44 <two+0x44>
      30:      	ldr	w8, [sp, #0x8]
      34:      	tbz	w8, #0x0, 0x24 <two+0x24>
      38:      	b	0x3c <two+0x3c>
      3c:      	bl	0x3c <two+0x3c>
      40:      	b	0x24 <two+0x24>
      44:      	ldp	x29, x30, [sp, #0x10]
      48:      	add	sp, sp, #0x20
      4c:      	ret
      50:      	bl	0x50 <two+0x50>
      54:      	b	0x44 <two+0x44>

Disassembly of section .text.u128c:

0000000000000000 <u128c>:
       0:      	sub	sp, sp, #0x30
       4:      	mov	v0.d[0], x0
       8:      	mov	v0.d[1], x1
       c:      	str	w2, [sp, #0x8]
      10:      	str	q0, [sp, #0x10]
      14:      	strb	w2, [sp, #0x2f]
      18:      	subs	x8, x0, #0x3e8
      1c:      	cset	w8, hi
      20:      	subs	x9, x1, #0x0
      24:      	cset	w9, hi
      28:      	subs	x10, x1, #0x0
      2c:      	csel	w8, w8, w9, eq
      30:      	tbnz	w8, #0x0, 0x40 <u128c+0x40>
      34:      	b	0x38 <u128c+0x38>
      38:      	strb	wzr, [sp, #0xf]
      3c:      	b	0x4c <u128c+0x4c>
      40:      	ldr	w8, [sp, #0x8]
      44:      	strb	w8, [sp, #0xf]
      48:      	b	0x4c <u128c+0x4c>
      4c:      	ldrb	w8, [sp, #0xf]
      50:      	and	w0, w8, #0x1
      54:      	add	sp, sp, #0x30
      58:      	ret

Disassembly of section .text.val:

0000000000000000 <val>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x0
      14:      	b.gt	0x24 <val+0x24>
      18:      	b	0x1c <val+0x1c>
      1c:      	strb	wzr, [sp, #0x7]
      20:      	b	0x38 <val+0x38>
      24:      	ldr	w8, [sp]
      28:      	subs	w8, w8, #0xa
      2c:      	cset	w8, lt
      30:      	strb	w8, [sp, #0x7]
      34:      	b	0x38 <val+0x38>
      38:      	ldrb	w8, [sp, #0x7]
      3c:      	and	w0, w8, #0x1
      40:      	add	sp, sp, #0x10
      44:      	ret

Disassembly of section .text.valor:

0000000000000000 <valor>:
       0:      	sub	sp, sp, #0x10
       4:      	str	w1, [sp]
       8:      	str	w0, [sp, #0x8]
       c:      	str	w1, [sp, #0xc]
      10:      	subs	w8, w0, #0x0
      14:      	b.gt	0x30 <valor+0x30>
      18:      	b	0x1c <valor+0x1c>
      1c:      	ldr	w8, [sp]
      20:      	subs	w8, w8, #0xa
      24:      	cset	w8, lt
      28:      	strb	w8, [sp, #0x7]
      2c:      	b	0x3c <valor+0x3c>
      30:      	mov	w8, #0x1                // =1
      34:      	strb	w8, [sp, #0x7]
      38:      	b	0x3c <valor+0x3c>
      3c:      	ldrb	w8, [sp, #0x7]
      40:      	and	w0, w8, #0x1
      44:      	add	sp, sp, #0x10
      48:      	ret

Disassembly of section .text.wh:

0000000000000000 <wh>:
       0:      	sub	sp, sp, #0x50
       4:      	stp	x29, x30, [sp, #0x40]
       8:      	add	x29, sp, #0x40
       c:      	str	x0, [sp, #0x18]
      10:      	str	x1, [sp, #0x20]
      14:      	stur	x0, [x29, #-0x10]
      18:      	stur	x1, [x29, #-0x8]
      1c:      	stur	xzr, [x29, #-0x18]
      20:      	b	0x24 <wh+0x24>
      24:      	ldr	x9, [sp, #0x20]
      28:      	ldur	x8, [x29, #-0x18]
      2c:      	subs	x8, x8, x9
      30:      	b.lo	0x48 <wh+0x48>
      34:      	b	0x38 <wh+0x38>
      38:      	ldur	x0, [x29, #-0x18]
      3c:      	ldp	x29, x30, [sp, #0x40]
      40:      	add	sp, sp, #0x50
      44:      	ret
      48:      	ldr	x9, [sp, #0x20]
      4c:      	ldur	x8, [x29, #-0x18]
      50:      	str	x8, [sp, #0x10]
      54:      	subs	x8, x8, x9
      58:      	b.hs	0x78 <wh+0x78>
      5c:      	b	0x60 <wh+0x60>
      60:      	ldr	x8, [sp, #0x18]
      64:      	ldr	x9, [sp, #0x10]
      68:      	add	x8, x8, x9
      6c:      	ldrb	w8, [x8]
      70:      	cbnz	w8, 0x8c <wh+0x8c>
      74:      	b	0x38 <wh+0x38>
      78:      	ldr	x1, [sp, #0x20]
      7c:      	ldr	x0, [sp, #0x10]
      80:      	adrp	x2, 0x0 <wh>
      84:      	add	x2, x2, #0x0
      88:      	bl	0x88 <wh+0x88>
      8c:      	ldur	x9, [x29, #-0x18]
      90:      	add	x8, x9, #0x1
      94:      	str	x8, [sp, #0x8]
      98:      	subs	x8, x8, x9
      9c:      	b.lo	0xb0 <wh+0xb0>
      a0:      	b	0xa4 <wh+0xa4>
      a4:      	ldr	x8, [sp, #0x8]
      a8:      	stur	x8, [x29, #-0x18]
      ac:      	b	0x24 <wh+0x24>
      b0:      	adrp	x0, 0x0 <wh>
      b4:      	add	x0, x0, #0x0
      b8:      	bl	0xb8 <wh+0xb8>

Disassembly of section .text.wh2:

0000000000000000 <wh2>:
       0:      	sub	sp, sp, #0x60
       4:      	stp	x29, x30, [sp, #0x50]
       8:      	add	x29, sp, #0x50
       c:      	str	x0, [sp, #0x18]
      10:      	str	x1, [sp, #0x20]
      14:      	str	w2, [sp, #0x28]
      18:      	stur	x0, [x29, #-0x18]
      1c:      	stur	x1, [x29, #-0x10]
      20:      	stur	w2, [x29, #-0x4]
      24:      	stur	wzr, [x29, #-0x24]
      28:      	stur	xzr, [x29, #-0x20]
      2c:      	b	0x30 <wh2+0x30>
      30:      	ldr	x9, [sp, #0x20]
      34:      	ldur	x8, [x29, #-0x20]
      38:      	subs	x8, x8, x9
      3c:      	b.lo	0x54 <wh2+0x54>
      40:      	b	0x44 <wh2+0x44>
      44:      	ldur	w0, [x29, #-0x24]
      48:      	ldp	x29, x30, [sp, #0x50]
      4c:      	add	sp, sp, #0x60
      50:      	ret
      54:      	ldr	w9, [sp, #0x28]
      58:      	ldur	w8, [x29, #-0x24]
      5c:      	subs	w8, w8, w9
      60:      	b.ge	0x44 <wh2+0x44>
      64:      	b	0x68 <wh2+0x68>
      68:      	ldr	x9, [sp, #0x20]
      6c:      	ldur	x8, [x29, #-0x20]
      70:      	str	x8, [sp, #0x10]
      74:      	subs	x8, x8, x9
      78:      	b.hs	0xa4 <wh2+0xa4>
      7c:      	b	0x80 <wh2+0x80>
      80:      	ldr	x8, [sp, #0x18]
      84:      	ldr	x9, [sp, #0x10]
      88:      	ldr	w9, [x8, x9, lsl #2]
      8c:      	ldur	w8, [x29, #-0x24]
      90:      	adds	w8, w8, w9
      94:      	str	w8, [sp, #0xc]
      98:      	cset	w8, vs
      9c:      	tbnz	w8, #0x0, 0xd8 <wh2+0xd8>
      a0:      	b	0xb8 <wh2+0xb8>
      a4:      	ldr	x1, [sp, #0x20]
      a8:      	ldr	x0, [sp, #0x10]
      ac:      	adrp	x2, 0x0 <wh2>
      b0:      	add	x2, x2, #0x0
      b4:      	bl	0xb4 <wh2+0xb4>
      b8:      	ldr	w8, [sp, #0xc]
      bc:      	stur	w8, [x29, #-0x24]
      c0:      	ldur	x9, [x29, #-0x20]
      c4:      	add	x8, x9, #0x1
      c8:      	str	x8, [sp]
      cc:      	subs	x8, x8, x9
      d0:      	b.lo	0xf0 <wh2+0xf0>
      d4:      	b	0xe4 <wh2+0xe4>
      d8:      	adrp	x0, 0x0 <wh2>
      dc:      	add	x0, x0, #0x0
      e0:      	bl	0xe0 <wh2+0xe0>
      e4:      	ldr	x8, [sp]
      e8:      	stur	x8, [x29, #-0x20]
      ec:      	b	0x30 <wh2+0x30>
      f0:      	adrp	x0, 0x0 <wh2>
      f4:      	add	x0, x0, #0x0
      f8:      	bl	0xf8 <wh2+0xf8>

Disassembly of section .text.xorish:

0000000000000000 <xorish>:
       0:      	sub	sp, sp, #0x20
       4:      	str	w1, [sp, #0xc]
       8:      	str	w2, [sp, #0x10]
       c:      	strb	w0, [sp, #0x1a]
      10:      	strb	w1, [sp, #0x1b]
      14:      	str	w2, [sp, #0x1c]
      18:      	tbnz	w0, #0x0, 0x2c <xorish+0x2c>
      1c:      	b	0x20 <xorish+0x20>
      20:      	ldr	w8, [sp, #0xc]
      24:      	tbz	w8, #0x0, 0x3c <xorish+0x3c>
      28:      	b	0x2c <xorish+0x2c>
      2c:      	ldr	w8, [sp, #0x10]
      30:      	subs	w8, w8, #0x0
      34:      	b.gt	0x48 <xorish+0x48>
      38:      	b	0x3c <xorish+0x3c>
      3c:      	mov	w8, #0x9                // =9
      40:      	str	w8, [sp, #0x14]
      44:      	b	0x54 <xorish+0x54>
      48:      	mov	w8, #0x5                // =5
      4c:      	str	w8, [sp, #0x14]
      50:      	b	0x54 <xorish+0x54>
      54:      	ldr	w0, [sp, #0x14]
      58:      	add	sp, sp, #0x20
      5c:      	ret
