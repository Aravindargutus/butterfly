0000000100000a24 <d::p>:
; d::p():
; review-eng/d.rs:5
100000a24:     	sub	sp, sp, #0x20
100000a28:     	stp	x29, x30, [sp, #0x10]
100000a2c:     	add	x29, sp, #0x10
100000a30:     	stur	w0, [x29, #-0x4]
100000a34:     	bl	0x100000988 <core::hint::black_box::<i32>>
100000a38:     	subs	w8, w0, #0x5
100000a3c:     	cset	w0, gt
100000a40:     	ldp	x29, x30, [sp, #0x10]
100000a44:     	add	sp, sp, #0x20
100000a48:     	ret

0000000100000a4c <d::fl>:
; d::fl():
; review-eng/d.rs:8
100000a4c:     	sub	sp, sp, #0x20
100000a50:     	str	w0, [sp]
100000a54:     	str	d0, [sp, #0x8]
100000a58:     	str	d1, [sp, #0x10]
100000a5c:     	strb	w0, [sp, #0x1f]
100000a60:     	fcmp	d0, d1
100000a64:     	b.ls	0x100000a74 <d::fl+0x28>
100000a68:     	b	0x100000a6c <d::fl+0x20>
100000a6c:     	str	wzr, [sp, #0x4]
100000a70:     	b	0x100000a8c <d::fl+0x40>
100000a74:     	ldr	w8, [sp]
; review-eng/d.rs:8
100000a78:     	tbz	w8, #0x0, 0x100000a6c <d::fl+0x20>
100000a7c:     	b	0x100000a80 <d::fl+0x34>
100000a80:     	mov	w8, #0x1                ; =1
100000a84:     	str	w8, [sp, #0x4]
100000a88:     	b	0x100000a8c <d::fl+0x40>
100000a8c:     	ldr	w0, [sp, #0x4]
100000a90:     	add	sp, sp, #0x20
100000a94:     	ret

0000000100000a98 <d::wh>:
; d::wh():
; review-eng/d.rs:7
100000a98:     	sub	sp, sp, #0x50
100000a9c:     	stp	x29, x30, [sp, #0x40]
100000aa0:     	add	x29, sp, #0x40
100000aa4:     	str	x0, [sp, #0x18]
100000aa8:     	str	x1, [sp, #0x20]
100000aac:     	stur	x0, [x29, #-0x10]
100000ab0:     	stur	x1, [x29, #-0x8]
100000ab4:     	stur	xzr, [x29, #-0x18]
100000ab8:     	b	0x100000abc <d::wh+0x24>
100000abc:     	ldr	x9, [sp, #0x20]
; review-eng/d.rs:7
100000ac0:     	ldur	x8, [x29, #-0x18]
100000ac4:     	subs	x8, x8, x9
100000ac8:     	b.lo	0x100000ae0 <d::wh+0x48>
100000acc:     	b	0x100000ad0 <d::wh+0x38>
100000ad0:     	ldur	x0, [x29, #-0x18]
100000ad4:     	ldp	x29, x30, [sp, #0x40]
100000ad8:     	add	sp, sp, #0x50
100000adc:     	ret
100000ae0:     	ldr	x9, [sp, #0x20]
; review-eng/d.rs:7
100000ae4:     	ldur	x8, [x29, #-0x18]
100000ae8:     	str	x8, [sp, #0x10]
100000aec:     	subs	x8, x8, x9
100000af0:     	b.hs	0x100000b0c <d::wh+0x74>
100000af4:     	b	0x100000af8 <d::wh+0x60>
100000af8:     	ldr	x8, [sp, #0x18]
100000afc:     	ldr	x9, [sp, #0x10]
; review-eng/d.rs:7
100000b00:     	ldr	w8, [x8, x9, lsl #2]
100000b04:     	cbnz	w8, 0x100000b20 <d::wh+0x88>
100000b08:     	b	0x100000ad0 <d::wh+0x38>
100000b0c:     	ldr	x1, [sp, #0x20]
100000b10:     	ldr	x0, [sp, #0x10]
; review-eng/d.rs:7
100000b14:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000b18:     	add	x2, x2, #0x40
100000b1c:     	bl	0x100035508 <core::panicking::panic_bounds_check>
100000b20:     	ldur	x9, [x29, #-0x18]
100000b24:     	add	x8, x9, #0x1
100000b28:     	str	x8, [sp, #0x8]
100000b2c:     	subs	x8, x8, x9
100000b30:     	b.lo	0x100000b44 <d::wh+0xac>
100000b34:     	b	0x100000b38 <d::wh+0xa0>
100000b38:     	ldr	x8, [sp, #0x8]
; review-eng/d.rs:7
100000b3c:     	stur	x8, [x29, #-0x18]
100000b40:     	b	0x100000abc <d::wh+0x24>
100000b44:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000b48:     	add	x0, x0, #0x58
100000b4c:     	bl	0x10003578c <core::panicking::panic_const::panic_const_add_overflow>

0000000100000b50 <d::big>:
; d::big():
; review-eng/d.rs:9
100000b50:     	sub	sp, sp, #0x30
100000b54:     	mov.d	v0[0], x0
100000b58:     	mov.d	v0[1], x1
100000b5c:     	str	w2, [sp, #0x8]
100000b60:     	str	q0, [sp, #0x10]
100000b64:     	strb	w2, [sp, #0x2f]
100000b68:     	subs	x8, x0, #0x3e8
100000b6c:     	cset	w8, hi
100000b70:     	subs	x9, x1, #0x0
100000b74:     	cset	w9, hi
100000b78:     	subs	x10, x1, #0x0
100000b7c:     	csel	w8, w8, w9, eq
100000b80:     	tbnz	w8, #0x0, 0x100000b90 <d::big+0x40>
100000b84:     	b	0x100000b88 <d::big+0x38>
100000b88:     	str	wzr, [sp, #0xc]
100000b8c:     	b	0x100000ba8 <d::big+0x58>
100000b90:     	ldr	w8, [sp, #0x8]
; review-eng/d.rs:9
100000b94:     	tbz	w8, #0x0, 0x100000b88 <d::big+0x38>
100000b98:     	b	0x100000b9c <d::big+0x4c>
100000b9c:     	mov	w8, #0x1                ; =1
100000ba0:     	str	w8, [sp, #0xc]
100000ba4:     	b	0x100000ba8 <d::big+0x58>
100000ba8:     	ldr	w0, [sp, #0xc]
100000bac:     	add	sp, sp, #0x30
100000bb0:     	ret

0000000100000bb4 <d::mac>:
; d::mac():
; review-eng/d.rs:12
100000bb4:     	sub	sp, sp, #0x10
100000bb8:     	str	w1, [sp]
100000bbc:     	str	w0, [sp, #0x8]
100000bc0:     	str	w1, [sp, #0xc]
100000bc4:     	subs	w8, w0, #0x0
100000bc8:     	b.gt	0x100000bd8 <d::mac+0x24>
100000bcc:     	b	0x100000bd0 <d::mac+0x1c>
100000bd0:     	str	wzr, [sp, #0x4]
100000bd4:     	b	0x100000bf4 <d::mac+0x40>
100000bd8:     	ldr	w8, [sp]
; review-eng/d.rs:12
100000bdc:     	subs	w8, w8, #0x0
100000be0:     	b.le	0x100000bd0 <d::mac+0x1c>
100000be4:     	b	0x100000be8 <d::mac+0x34>
100000be8:     	mov	w8, #0x1                ; =1
100000bec:     	str	w8, [sp, #0x4]
100000bf0:     	b	0x100000bf4 <d::mac+0x40>
100000bf4:     	ldr	w0, [sp, #0x4]
100000bf8:     	add	sp, sp, #0x10
100000bfc:     	ret

0000000100000c00 <d::ovf>:
; d::ovf():
; review-eng/d.rs:10
100000c00:     	sub	sp, sp, #0x30
100000c04:     	stp	x29, x30, [sp, #0x20]
100000c08:     	add	x29, sp, #0x20
100000c0c:     	str	w1, [sp, #0xc]
100000c10:     	stur	w0, [x29, #-0x8]
100000c14:     	stur	w1, [x29, #-0x4]
100000c18:     	adds	w8, w0, #0x1
100000c1c:     	str	w8, [sp, #0x10]
100000c20:     	cset	w8, vs
100000c24:     	tbnz	w8, #0x0, 0x100000c40 <d::ovf+0x40>
100000c28:     	b	0x100000c2c <d::ovf+0x2c>
100000c2c:     	ldr	w8, [sp, #0x10]
100000c30:     	ldr	w9, [sp, #0xc]
; review-eng/d.rs:10
100000c34:     	subs	w8, w8, w9
100000c38:     	b.gt	0x100000c54 <d::ovf+0x54>
100000c3c:     	b	0x100000c4c <d::ovf+0x4c>
100000c40:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000c44:     	add	x0, x0, #0x70
100000c48:     	bl	0x10003578c <core::panicking::panic_const::panic_const_add_overflow>
100000c4c:     	stur	wzr, [x29, #-0xc]
100000c50:     	b	0x100000c70 <d::ovf+0x70>
100000c54:     	ldr	w8, [sp, #0xc]
; review-eng/d.rs:10
100000c58:     	subs	w8, w8, #0x0
100000c5c:     	b.le	0x100000c4c <d::ovf+0x4c>
100000c60:     	b	0x100000c64 <d::ovf+0x64>
100000c64:     	mov	w8, #0x1                ; =1
100000c68:     	stur	w8, [x29, #-0xc]
100000c6c:     	b	0x100000c70 <d::ovf+0x70>
100000c70:     	ldur	w0, [x29, #-0xc]
100000c74:     	ldp	x29, x30, [sp, #0x20]
100000c78:     	add	sp, sp, #0x30
100000c7c:     	ret

0000000100000c80 <d::val>:
; d::val():
; review-eng/d.rs:1
100000c80:     	sub	sp, sp, #0x10
100000c84:     	str	w1, [sp]
100000c88:     	str	w0, [sp, #0x8]
100000c8c:     	str	w1, [sp, #0xc]
100000c90:     	subs	w8, w0, #0x0
100000c94:     	b.gt	0x100000ca4 <d::val+0x24>
100000c98:     	b	0x100000c9c <d::val+0x1c>
100000c9c:     	strb	wzr, [sp, #0x7]
100000ca0:     	b	0x100000cb8 <d::val+0x38>
100000ca4:     	ldr	w8, [sp]
; review-eng/d.rs:1
100000ca8:     	subs	w8, w8, #0xa
100000cac:     	cset	w8, lt
100000cb0:     	strb	w8, [sp, #0x7]
100000cb4:     	b	0x100000cb8 <d::val+0x38>
100000cb8:     	ldrb	w8, [sp, #0x7]
100000cbc:     	and	w0, w8, #0x1
100000cc0:     	add	sp, sp, #0x10
100000cc4:     	ret

0000000100000cc8 <d::main>:
; d::main():
; review-eng/d.rs:13
100000cc8:     	stp	x28, x27, [sp, #-0x20]!
100000ccc:     	stp	x29, x30, [sp, #0x10]
100000cd0:     	add	x29, sp, #0x10
100000cd4:     	sub	sp, sp, #0x230
; review-eng/d.rs:14
100000cd8:     	sub	x8, x29, #0xb8
100000cdc:     	str	x8, [sp, #0x58]
100000ce0:     	mov	w0, #0x3                ; =3
100000ce4:     	bl	0x100000988 <core::hint::black_box::<i32>>
100000ce8:     	mov	x1, x0
100000cec:     	str	w1, [sp, #0xc]
100000cf0:     	stur	w1, [x29, #-0x14]
; review-eng/d.rs:15
100000cf4:     	mov	x0, x1
100000cf8:     	bl	0x100000c80 <d::val>
100000cfc:     	ldr	w1, [sp, #0xc]
100000d00:     	add	x8, sp, #0xb2
100000d04:     	str	x8, [sp, #0x10]
100000d08:     	strb	w0, [sp, #0xb2]
100000d0c:     	mov	x0, x1
100000d10:     	bl	0x100001078 <d::ret_or>
100000d14:     	mov	x8, x0
100000d18:     	ldr	w0, [sp, #0xc]
100000d1c:     	add	x9, sp, #0xb3
100000d20:     	str	x9, [sp, #0x18]
100000d24:     	strb	w8, [sp, #0xb3]
100000d28:     	bl	0x100000f58 <d::same>
100000d2c:     	ldr	w1, [sp, #0xc]
100000d30:     	add	x8, sp, #0xb4
100000d34:     	str	x8, [sp, #0x20]
100000d38:     	str	w0, [sp, #0xb4]
100000d3c:     	mov	x0, x1
100000d40:     	bl	0x100000fa4 <d::calls>
100000d44:     	ldr	w1, [sp, #0xc]
100000d48:     	add	x8, sp, #0xb8
100000d4c:     	str	x8, [sp, #0x28]
100000d50:     	str	w0, [sp, #0xb8]
100000d54:     	mov	w8, #0x1                ; =1
100000d58:     	str	w8, [sp, #0x8]
100000d5c:     	mov	x0, x8
100000d60:     	and	w2, w8, #0x1
100000d64:     	bl	0x100001000 <d::guard>
100000d68:     	ldr	w8, [sp, #0xc]
100000d6c:     	add	x9, sp, #0xbc
100000d70:     	str	x9, [sp, #0x30]
100000d74:     	str	w0, [sp, #0xbc]
100000d78:     	add	x0, sp, #0xc8
100000d7c:     	str	w8, [sp, #0xc8]
100000d80:     	str	wzr, [sp, #0xcc]
100000d84:     	mov	w8, #0x2                ; =2
100000d88:     	mov	x1, x8
100000d8c:     	bl	0x100000a98 <d::wh>
100000d90:     	ldr	w8, [sp, #0x8]
100000d94:     	add	x9, sp, #0xc0
100000d98:     	str	x9, [sp, #0x38]
100000d9c:     	str	x0, [sp, #0xc0]
100000da0:     	fmov	d0, #1.00000000
100000da4:     	fmov	d1, #2.00000000
100000da8:     	and	w0, w8, #0x1
100000dac:     	bl	0x100000a4c <d::fl>
100000db0:     	ldr	w8, [sp, #0x8]
100000db4:     	mov	x9, x0
100000db8:     	ldr	w0, [sp, #0xc]
100000dbc:     	add	x10, sp, #0xd0
100000dc0:     	str	x10, [sp, #0x40]
100000dc4:     	str	w9, [sp, #0xd0]
100000dc8:     	asr	w9, w0, #31
100000dcc:     	mov	x10, x9
100000dd0:     	bfi	x0, x10, #32, #32
100000dd4:     	mov	x1, x9
100000dd8:     	bfi	x1, x9, #32, #32
100000ddc:     	and	w2, w8, #0x1
100000de0:     	bl	0x100000b50 <d::big>
100000de4:     	ldr	w1, [sp, #0xc]
100000de8:     	add	x8, sp, #0xd4
100000dec:     	str	x8, [sp, #0x48]
100000df0:     	str	w0, [sp, #0xd4]
100000df4:     	mov	x0, x1
100000df8:     	bl	0x100000c00 <d::ovf>
100000dfc:     	ldr	w1, [sp, #0xc]
100000e00:     	add	x8, sp, #0xd8
100000e04:     	str	x8, [sp, #0x50]
100000e08:     	str	w0, [sp, #0xd8]
100000e0c:     	mov	x0, x1
100000e10:     	bl	0x100000bb4 <d::mac>
100000e14:     	ldr	x17, [sp, #0x10]
100000e18:     	ldr	x16, [sp, #0x18]
100000e1c:     	ldr	x15, [sp, #0x20]
100000e20:     	ldr	x14, [sp, #0x28]
100000e24:     	ldr	x13, [sp, #0x30]
100000e28:     	ldr	x12, [sp, #0x38]
100000e2c:     	ldr	x11, [sp, #0x40]
100000e30:     	ldr	x10, [sp, #0x48]
100000e34:     	ldr	x9, [sp, #0x50]
100000e38:     	add	x8, sp, #0xdc
100000e3c:     	str	w0, [sp, #0xdc]
100000e40:     	str	x17, [sp, #0x60]
100000e44:     	str	x16, [sp, #0x68]
100000e48:     	str	x15, [sp, #0x70]
100000e4c:     	str	x14, [sp, #0x78]
100000e50:     	str	x13, [sp, #0x80]
100000e54:     	str	x12, [sp, #0x88]
100000e58:     	str	x11, [sp, #0x90]
100000e5c:     	str	x10, [sp, #0x98]
100000e60:     	str	x9, [sp, #0xa0]
100000e64:     	str	x8, [sp, #0xa8]
100000e68:     	ldr	x0, [sp, #0x60]
100000e6c:     	sub	x8, x29, #0xb8
100000e70:     	bl	0x100000888 <<core::fmt::rt::Argument>::new_display::<bool>>
100000e74:     	ldr	x0, [sp, #0x68]
100000e78:     	sub	x8, x29, #0xa8
100000e7c:     	bl	0x100000888 <<core::fmt::rt::Argument>::new_display::<bool>>
100000e80:     	ldr	x0, [sp, #0x70]
100000e84:     	sub	x8, x29, #0x98
100000e88:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000e8c:     	ldr	x0, [sp, #0x78]
100000e90:     	sub	x8, x29, #0x88
100000e94:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000e98:     	ldr	x0, [sp, #0x80]
100000e9c:     	sub	x8, x29, #0x78
100000ea0:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000ea4:     	ldr	x0, [sp, #0x88]
100000ea8:     	sub	x8, x29, #0x68
100000eac:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<usize>>
100000eb0:     	ldr	x0, [sp, #0x90]
100000eb4:     	sub	x8, x29, #0x58
100000eb8:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000ebc:     	ldr	x0, [sp, #0x98]
100000ec0:     	sub	x8, x29, #0x48
100000ec4:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000ec8:     	ldr	x0, [sp, #0xa0]
100000ecc:     	sub	x8, x29, #0x38
100000ed0:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000ed4:     	ldr	x0, [sp, #0xa8]
100000ed8:     	sub	x8, x29, #0x28
100000edc:     	bl	0x1000008e0 <<core::fmt::rt::Argument>::new_display::<i32>>
100000ee0:     	ldr	x8, [sp, #0x58]
100000ee4:     	ldr	q0, [x8]
100000ee8:     	add	x1, sp, #0xe0
100000eec:     	str	q0, [sp, #0xe0]
100000ef0:     	ldr	q0, [x8, #0x10]
100000ef4:     	str	q0, [sp, #0xf0]
100000ef8:     	ldr	q0, [x8, #0x20]
100000efc:     	str	q0, [sp, #0x100]
100000f00:     	ldr	q0, [x8, #0x30]
100000f04:     	str	q0, [sp, #0x110]
100000f08:     	ldr	q0, [x8, #0x40]
100000f0c:     	str	q0, [sp, #0x120]
100000f10:     	ldr	q0, [x8, #0x50]
100000f14:     	str	q0, [sp, #0x130]
100000f18:     	ldr	q0, [x8, #0x60]
100000f1c:     	str	q0, [sp, #0x140]
100000f20:     	ldr	q0, [x8, #0x70]
100000f24:     	str	q0, [sp, #0x150]
100000f28:     	ldr	q0, [x8, #0x80]
100000f2c:     	str	q0, [sp, #0x160]
100000f30:     	ldr	q0, [x8, #0x90]
100000f34:     	str	q0, [sp, #0x170]
100000f38:     	adrp	x0, 0x100036000 <GCC_except_table39+0x14>
100000f3c:     	add	x0, x0, #0xfdd
100000f40:     	bl	0x10000090c <<core::fmt::Arguments>::new::<31, 10>>
100000f44:     	bl	0x10001b94c <std::io::stdio::_print>
; review-eng/d.rs:16
100000f48:     	add	sp, sp, #0x230
100000f4c:     	ldp	x29, x30, [sp, #0x10]
100000f50:     	ldp	x28, x27, [sp], #0x20
100000f54:     	ret

0000000100000f58 <d::same>:
; d::same():
; review-eng/d.rs:3
100000f58:     	sub	sp, sp, #0x10
100000f5c:     	str	w0, [sp, #0x4]
100000f60:     	str	w0, [sp, #0xc]
100000f64:     	subs	w8, w0, #0x0
100000f68:     	b.gt	0x100000f7c <d::same+0x24>
100000f6c:     	b	0x100000f70 <d::same+0x18>
100000f70:     	mov	w8, #0x2                ; =2
100000f74:     	str	w8, [sp, #0x8]
100000f78:     	b	0x100000f98 <d::same+0x40>
100000f7c:     	ldr	w8, [sp, #0x4]
; review-eng/d.rs:3
100000f80:     	subs	w8, w8, #0x0
100000f84:     	b.le	0x100000f70 <d::same+0x18>
100000f88:     	b	0x100000f8c <d::same+0x34>
100000f8c:     	mov	w8, #0x1                ; =1
100000f90:     	str	w8, [sp, #0x8]
100000f94:     	b	0x100000f98 <d::same+0x40>
100000f98:     	ldr	w0, [sp, #0x8]
100000f9c:     	add	sp, sp, #0x10
100000fa0:     	ret

0000000100000fa4 <d::calls>:
; d::calls():
; review-eng/d.rs:4
100000fa4:     	sub	sp, sp, #0x20
100000fa8:     	stp	x29, x30, [sp, #0x10]
100000fac:     	add	x29, sp, #0x10
100000fb0:     	str	w1, [sp]
100000fb4:     	str	w0, [sp, #0x8]
100000fb8:     	stur	w1, [x29, #-0x4]
100000fbc:     	bl	0x100000a24 <d::p>
100000fc0:     	tbnz	w0, #0x0, 0x100000fd4 <d::calls+0x30>
100000fc4:     	b	0x100000fc8 <d::calls+0x24>
100000fc8:     	mov	w8, #0x16               ; =22
100000fcc:     	str	w8, [sp, #0x4]
100000fd0:     	b	0x100000ff0 <d::calls+0x4c>
100000fd4:     	ldr	w0, [sp]
; review-eng/d.rs:4
100000fd8:     	bl	0x100000a24 <d::p>
100000fdc:     	tbz	w0, #0x0, 0x100000fc8 <d::calls+0x24>
100000fe0:     	b	0x100000fe4 <d::calls+0x40>
100000fe4:     	mov	w8, #0xb                ; =11
100000fe8:     	str	w8, [sp, #0x4]
100000fec:     	b	0x100000ff0 <d::calls+0x4c>
100000ff0:     	ldr	w0, [sp, #0x4]
100000ff4:     	ldp	x29, x30, [sp, #0x10]
100000ff8:     	add	sp, sp, #0x20
100000ffc:     	ret

0000000100001000 <d::guard>:
; d::guard():
; review-eng/d.rs:6
100001000:     	sub	sp, sp, #0x30
100001004:     	str	w2, [sp, #0xc]
100001008:     	str	w0, [sp, #0x10]
10000100c:     	str	w1, [sp, #0x14]
100001010:     	strb	w2, [sp, #0x1f]
100001014:     	ldr	w8, [sp, #0x10]
100001018:     	mov	x0, x8
10000101c:     	mov	x8, x0
100001020:     	tbz	w8, #0x0, 0x100001044 <d::guard+0x44>
100001024:     	b	0x100001028 <d::guard+0x28>
100001028:     	add	x8, sp, #0x10
10000102c:     	add	x8, x8, #0x4
100001030:     	str	x8, [sp, #0x20]
100001034:     	ldr	w8, [sp, #0x14]
100001038:     	subs	w8, w8, #0x2
10000103c:     	b.gt	0x10000104c <d::guard+0x4c>
100001040:     	b	0x100001044 <d::guard+0x44>
100001044:     	str	wzr, [sp, #0x18]
100001048:     	b	0x10000106c <d::guard+0x6c>
10000104c:     	ldr	w8, [sp, #0xc]
; review-eng/d.rs:6
100001050:     	tbz	w8, #0x0, 0x100001044 <d::guard+0x44>
100001054:     	b	0x100001058 <d::guard+0x58>
100001058:     	ldr	w8, [sp, #0x14]
10000105c:     	str	w8, [sp, #0x2c]
100001060:     	mov	w8, #0x1                ; =1
100001064:     	str	w8, [sp, #0x18]
100001068:     	b	0x10000106c <d::guard+0x6c>
10000106c:     	ldr	w0, [sp, #0x18]
100001070:     	add	sp, sp, #0x30
100001074:     	ret

0000000100001078 <d::ret_or>:
; d::ret_or():
; review-eng/d.rs:2
100001078:     	sub	sp, sp, #0x10
10000107c:     	str	w1, [sp]
100001080:     	str	w0, [sp, #0x8]
100001084:     	str	w1, [sp, #0xc]
100001088:     	subs	w8, w0, #0x3
10000108c:     	b.eq	0x1000010a8 <d::ret_or+0x30>
100001090:     	b	0x100001094 <d::ret_or+0x1c>
100001094:     	ldr	w8, [sp]
; review-eng/d.rs:2
100001098:     	subs	w8, w8, #0x7
10000109c:     	cset	w8, eq
1000010a0:     	strb	w8, [sp, #0x7]
1000010a4:     	b	0x1000010b4 <d::ret_or+0x3c>
1000010a8:     	mov	w8, #0x1                ; =1
1000010ac:     	strb	w8, [sp, #0x7]
1000010b0:     	b	0x1000010b4 <d::ret_or+0x3c>
1000010b4:     	ldrb	w8, [sp, #0x7]
1000010b8:     	and	w0, w8, #0x1
1000010bc:     	add	sp, sp, #0x10
1000010c0:     	ret

0000000100024558 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100024558:     	stp	x29, x30, [sp, #-0x10]!
10002455c:     	mov	x29, sp
100024560:     	mov	x8, x1
100024564:     	cbz	x1, 0x10002457c <object::read::archive::parse_u64_digits+0x24>
100024568:     	ldrb	w9, [x0]
10002456c:     	cmp	w9, #0x20
100024570:     	b.ne	0x10002458c <object::read::archive::parse_u64_digits+0x34>
100024574:     	mov	x9, #0x0                ; =0
100024578:     	b	0x100024664 <object::read::archive::parse_u64_digits+0x10c>
10002457c:     	sub	w9, w2, #0x2
100024580:     	cmp	w9, #0x23
100024584:     	b.lo	0x100024598 <object::read::archive::parse_u64_digits+0x40>
100024588:     	b	0x10002467c <object::read::archive::parse_u64_digits+0x124>
10002458c:     	sub	w9, w2, #0x2
100024590:     	cmp	w9, #0x22
100024594:     	b.hi	0x100024670 <object::read::archive::parse_u64_digits+0x118>
100024598:     	mov	w10, w2
10002459c:     	cmp	w2, #0xa
1000245a0:     	b.ls	0x100024608 <object::read::archive::parse_u64_digits+0xb0>
1000245a4:     	mov	x11, #0x0               ; =0
1000245a8:     	mov	x1, x11
1000245ac:     	cbz	x8, 0x100024658 <object::read::archive::parse_u64_digits+0x100>
1000245b0:     	ldrb	w9, [x0], #0x1
1000245b4:     	cmp	w9, #0x20
1000245b8:     	b.eq	0x100024658 <object::read::archive::parse_u64_digits+0x100>
1000245bc:     	sub	w11, w9, #0x41
1000245c0:     	and	w11, w11, #0xffffffdf
1000245c4:     	add	w11, w11, #0xa
1000245c8:     	sub	w12, w9, #0x30
1000245cc:     	cmp	w9, #0x39
1000245d0:     	csel	w11, w11, w12, hi
1000245d4:     	cmp	w11, w2
1000245d8:     	b.hs	0x100024660 <object::read::archive::parse_u64_digits+0x108>
1000245dc:     	mov	x9, #0x0                ; =0
1000245e0:     	umulh	x12, x1, x10
1000245e4:     	cmp	xzr, x12
1000245e8:     	cset	w13, ne
1000245ec:     	mul	x12, x1, x10
1000245f0:     	adds	x11, x12, w11, uxtw
1000245f4:     	cset	w12, hs
1000245f8:     	tbnz	w13, #0x0, 0x100024664 <object::read::archive::parse_u64_digits+0x10c>
1000245fc:     	sub	x8, x8, #0x1
100024600:     	tbz	w12, #0x0, 0x1000245a8 <object::read::archive::parse_u64_digits+0x50>
100024604:     	b	0x100024664 <object::read::archive::parse_u64_digits+0x10c>
100024608:     	mov	x11, #0x0               ; =0
10002460c:     	mov	x1, x11
100024610:     	cbz	x8, 0x100024658 <object::read::archive::parse_u64_digits+0x100>
100024614:     	ldrb	w9, [x0], #0x1
100024618:     	cmp	w9, #0x20
10002461c:     	b.eq	0x100024658 <object::read::archive::parse_u64_digits+0x100>
100024620:     	sub	w11, w9, #0x30
100024624:     	cmp	w11, w2
100024628:     	b.hs	0x100024660 <object::read::archive::parse_u64_digits+0x108>
10002462c:     	mov	x9, #0x0                ; =0
100024630:     	umulh	x12, x1, x10
100024634:     	cmp	xzr, x12
100024638:     	cset	w13, ne
10002463c:     	mul	x12, x1, x10
100024640:     	adds	x11, x12, w11, uxtw
100024644:     	cset	w12, hs
100024648:     	tbnz	w13, #0x0, 0x100024664 <object::read::archive::parse_u64_digits+0x10c>
10002464c:     	sub	x8, x8, #0x1
100024650:     	tbz	w12, #0x0, 0x10002460c <object::read::archive::parse_u64_digits+0xb4>
100024654:     	b	0x100024664 <object::read::archive::parse_u64_digits+0x10c>
100024658:     	mov	w9, #0x1                ; =1
10002465c:     	b	0x100024664 <object::read::archive::parse_u64_digits+0x10c>
100024660:     	mov	x9, #0x0                ; =0
100024664:     	mov	x0, x9
100024668:     	ldp	x29, x30, [sp], #0x10
10002466c:     	ret
100024670:     	ldrb	w8, [x0]
100024674:     	cmp	w8, #0x20
100024678:     	b.ne	0x100024688 <object::read::archive::parse_u64_digits+0x130>
10002467c:     	mov	x1, #0x0                ; =0
100024680:     	mov	w9, #0x1                ; =1
100024684:     	b	0x100024664 <object::read::archive::parse_u64_digits+0x10c>
100024688:     	adrp	x0, 0x100039000 <dyld_stub_binder+0x100039000>
10002468c:     	add	x0, x0, #0xe6d
100024690:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024694:     	add	x2, x2, #0x88
100024698:     	mov	w1, #0x8f               ; =143
10002469c:     	bl	0x100035678 <core::panicking::panic_fmt>

00000001000246a0 <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
1000246a0:     	stp	x29, x30, [sp, #-0x10]!
1000246a4:     	mov	x29, sp
1000246a8:     	mov	x9, x0
1000246ac:     	cbz	x1, 0x1000246bc <object::read::archive::parse_sysv_extended_name+0x1c>
1000246b0:     	ldrb	w8, [x9]
1000246b4:     	cmp	w8, #0x20
1000246b8:     	b.eq	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
1000246bc:     	mov	x10, #0x0               ; =0
1000246c0:     	mov	w11, #0xa               ; =10
1000246c4:     	cbz	x1, 0x100024710 <object::read::archive::parse_sysv_extended_name+0x70>
1000246c8:     	ldrb	w8, [x9], #0x1
1000246cc:     	cmp	w8, #0x20
1000246d0:     	b.eq	0x100024710 <object::read::archive::parse_sysv_extended_name+0x70>
1000246d4:     	sub	w8, w8, #0x30
1000246d8:     	cmp	w8, #0x9
1000246dc:     	b.hi	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
1000246e0:     	mov	x0, #0x0                ; =0
1000246e4:     	umulh	x12, x10, x11
1000246e8:     	cmp	xzr, x12
1000246ec:     	cset	w13, ne
1000246f0:     	add	x10, x10, x10, lsl #2
1000246f4:     	lsl	x10, x10, #1
1000246f8:     	adds	x10, x10, w8, uxtw
1000246fc:     	cset	w12, hs
100024700:     	tbnz	w13, #0x0, 0x1000248c0 <object::read::archive::parse_sysv_extended_name+0x220>
100024704:     	sub	x1, x1, #0x1
100024708:     	tbz	w12, #0x0, 0x1000246c4 <object::read::archive::parse_sysv_extended_name+0x24>
10002470c:     	b	0x1000248c0 <object::read::archive::parse_sysv_extended_name+0x220>
100024710:     	subs	x1, x3, x10
100024714:     	b.lo	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
100024718:     	b.ls	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
10002471c:     	add	x9, x2, x10
100024720:     	cmp	x1, #0xf
100024724:     	b.hi	0x100024754 <object::read::archive::parse_sysv_extended_name+0xb4>
100024728:     	mov	x11, x1
10002472c:     	mov	x10, x9
100024730:     	ldrb	w8, [x10]
100024734:     	cmp	w8, #0x0
100024738:     	ccmp	w8, #0xa, #0x4, ne
10002473c:     	b.eq	0x100024784 <object::read::archive::parse_sysv_extended_name+0xe4>
100024740:     	mov	x0, #0x0                ; =0
100024744:     	add	x10, x10, #0x1
100024748:     	subs	x11, x11, #0x1
10002474c:     	b.ne	0x100024730 <object::read::archive::parse_sysv_extended_name+0x90>
100024750:     	b	0x1000248c0 <object::read::archive::parse_sysv_extended_name+0x220>
100024754:     	ldr	q0, [x9]
100024758:     	movi.16b	v1, #0xa
10002475c:     	cmeq.16b	v1, v0, v1
100024760:     	cmeq.16b	v0, v0, #0
100024764:     	orr.16b	v0, v1, v0
100024768:     	shrn.8b	v0, v0, #0x4
10002476c:     	fmov	x8, d0
100024770:     	ands	x8, x8, #0x8888888888888888
100024774:     	b.eq	0x1000247bc <object::read::archive::parse_sysv_extended_name+0x11c>
100024778:     	rbit	x8, x8
10002477c:     	clz	x8, x8
100024780:     	add	x10, x9, x8, lsr #2
100024784:     	sub	x8, x10, x9
100024788:     	cmp	x8, x1
10002478c:     	b.hs	0x10002491c <object::read::archive::parse_sysv_extended_name+0x27c>
100024790:     	ldrb	w10, [x9, x8]
100024794:     	cmp	w10, #0xa
100024798:     	b.ne	0x1000247b4 <object::read::archive::parse_sysv_extended_name+0x114>
10002479c:     	cbz	x8, 0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
1000247a0:     	sub	x8, x8, #0x1
1000247a4:     	ldrb	w10, [x9, x8]
1000247a8:     	cmp	w10, #0x2f
1000247ac:     	csel	x0, x9, xzr, eq
1000247b0:     	b	0x1000248c0 <object::read::archive::parse_sysv_extended_name+0x220>
1000247b4:     	mov	x0, x9
1000247b8:     	b	0x1000248c0 <object::read::archive::parse_sysv_extended_name+0x220>
1000247bc:     	add	x8, x2, x3
1000247c0:     	and	x12, x9, #0xf
1000247c4:     	mov	w11, #0x10              ; =16
1000247c8:     	sub	x13, x11, x12
1000247cc:     	add	x11, x9, x13
1000247d0:     	cmp	x1, #0x20
1000247d4:     	b.lo	0x100024844 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000247d8:     	sub	x14, x3, #0x20
1000247dc:     	add	x13, x13, x10
1000247e0:     	cmp	x13, x14
1000247e4:     	b.gt	0x100024844 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000247e8:     	sub	x11, x8, #0x20
1000247ec:     	sub	x10, x10, x12
1000247f0:     	add	x10, x2, x10
1000247f4:     	add	x10, x10, #0x20
1000247f8:     	movi.16b	v0, #0xa
1000247fc:     	mov	x12, x10
100024800:     	ldr	q1, [x12, #-0x10]!
100024804:     	ldr	q2, [x10]
100024808:     	cmeq.16b	v3, v1, v0
10002480c:     	cmeq.16b	v4, v2, v0
100024810:     	cmeq.16b	v1, v1, #0
100024814:     	cmeq.16b	v5, v2, #0
100024818:     	orr.16b	v2, v1, v3
10002481c:     	orr.16b	v1, v5, v4
100024820:     	orr.16b	v3, v1, v2
100024824:     	umaxp.16b	v3, v3, v3
100024828:     	fmov	x13, d3
10002482c:     	cbnz	x13, 0x1000248cc <object::read::archive::parse_sysv_extended_name+0x22c>
100024830:     	add	x10, x10, #0x20
100024834:     	add	x12, x12, #0x20
100024838:     	cmp	x12, x11
10002483c:     	b.ls	0x1000247fc <object::read::archive::parse_sysv_extended_name+0x15c>
100024840:     	sub	x11, x10, #0x10
100024844:     	sub	x10, x8, #0x10
100024848:     	cmp	x11, x10
10002484c:     	b.hi	0x100024880 <object::read::archive::parse_sysv_extended_name+0x1e0>
100024850:     	movi.16b	v0, #0xa
100024854:     	ldr	q1, [x11]
100024858:     	cmeq.16b	v2, v1, v0
10002485c:     	cmeq.16b	v1, v1, #0
100024860:     	orr.16b	v1, v1, v2
100024864:     	shrn.8b	v1, v1, #0x4
100024868:     	fmov	x12, d1
10002486c:     	ands	x12, x12, #0x8888888888888888
100024870:     	b.ne	0x1000248f0 <object::read::archive::parse_sysv_extended_name+0x250>
100024874:     	add	x11, x11, #0x10
100024878:     	cmp	x11, x10
10002487c:     	b.ls	0x100024854 <object::read::archive::parse_sysv_extended_name+0x1b4>
100024880:     	cmp	x11, x8
100024884:     	b.hs	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
100024888:     	ldr	q0, [x8, #-0x10]!
10002488c:     	movi.16b	v1, #0xa
100024890:     	cmeq.16b	v1, v0, v1
100024894:     	cmeq.16b	v0, v0, #0
100024898:     	orr.16b	v0, v0, v1
10002489c:     	shrn.8b	v0, v0, #0x4
1000248a0:     	fmov	x10, d0
1000248a4:     	ands	x10, x10, #0x8888888888888888
1000248a8:     	b.eq	0x1000248bc <object::read::archive::parse_sysv_extended_name+0x21c>
1000248ac:     	rbit	x10, x10
1000248b0:     	clz	x10, x10
1000248b4:     	add	x10, x8, x10, lsr #2
1000248b8:     	b	0x100024784 <object::read::archive::parse_sysv_extended_name+0xe4>
1000248bc:     	mov	x0, #0x0                ; =0
1000248c0:     	mov	x1, x8
1000248c4:     	ldp	x29, x30, [sp], #0x10
1000248c8:     	ret
1000248cc:     	shrn.8b	v0, v2, #0x4
1000248d0:     	fmov	x8, d0
1000248d4:     	ands	x8, x8, #0x8888888888888888
1000248d8:     	b.eq	0x100024900 <object::read::archive::parse_sysv_extended_name+0x260>
1000248dc:     	rbit	x8, x8
1000248e0:     	clz	x8, x8
1000248e4:     	add	x8, x10, x8, lsr #2
1000248e8:     	sub	x10, x8, #0x10
1000248ec:     	b	0x100024784 <object::read::archive::parse_sysv_extended_name+0xe4>
1000248f0:     	rbit	x8, x12
1000248f4:     	clz	x8, x8
1000248f8:     	add	x10, x11, x8, lsr #2
1000248fc:     	b	0x100024784 <object::read::archive::parse_sysv_extended_name+0xe4>
100024900:     	shrn.8b	v0, v1, #0x4
100024904:     	fmov	x8, d0
100024908:     	and	x8, x8, #0x8888888888888888
10002490c:     	rbit	x8, x8
100024910:     	clz	x8, x8
100024914:     	add	x10, x10, x8, lsr #2
100024918:     	b	0x100024784 <object::read::archive::parse_sysv_extended_name+0xe4>
10002491c:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024920:     	add	x2, x2, #0xa0
100024924:     	mov	x0, x8
100024928:     	bl	0x100035508 <core::panicking::panic_bounds_check>
