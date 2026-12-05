0000000100000b18 <m::fl>:
; m::fl():
; review-eng/m.rs:7
100000b18:     	sub	sp, sp, #0x20
100000b1c:     	str	w0, [sp]
100000b20:     	str	d0, [sp, #0x8]
100000b24:     	str	d1, [sp, #0x10]
100000b28:     	strb	w0, [sp, #0x1f]
100000b2c:     	fcmp	d0, d1
100000b30:     	b.ls	0x100000b40 <m::fl+0x28>
100000b34:     	b	0x100000b38 <m::fl+0x20>
100000b38:     	str	wzr, [sp, #0x4]
100000b3c:     	b	0x100000b58 <m::fl+0x40>
100000b40:     	ldr	w8, [sp]
; review-eng/m.rs:7
100000b44:     	tbz	w8, #0x0, 0x100000b38 <m::fl+0x20>
100000b48:     	b	0x100000b4c <m::fl+0x34>
100000b4c:     	mov	w8, #0x1                ; =1
100000b50:     	str	w8, [sp, #0x4]
100000b54:     	b	0x100000b58 <m::fl+0x40>
100000b58:     	ldr	w0, [sp, #0x4]
100000b5c:     	add	sp, sp, #0x20
100000b60:     	ret

0000000100000b64 <m::wh>:
; m::wh():
; review-eng/m.rs:6
100000b64:     	sub	sp, sp, #0x50
100000b68:     	stp	x29, x30, [sp, #0x40]
100000b6c:     	add	x29, sp, #0x40
100000b70:     	str	x0, [sp, #0x18]
100000b74:     	str	x1, [sp, #0x20]
100000b78:     	stur	x0, [x29, #-0x10]
100000b7c:     	stur	x1, [x29, #-0x8]
100000b80:     	stur	xzr, [x29, #-0x18]
100000b84:     	b	0x100000b88 <m::wh+0x24>
100000b88:     	ldr	x9, [sp, #0x20]
; review-eng/m.rs:6
100000b8c:     	ldur	x8, [x29, #-0x18]
100000b90:     	subs	x8, x8, x9
100000b94:     	b.lo	0x100000bac <m::wh+0x48>
100000b98:     	b	0x100000b9c <m::wh+0x38>
100000b9c:     	ldur	x0, [x29, #-0x18]
100000ba0:     	ldp	x29, x30, [sp, #0x40]
100000ba4:     	add	sp, sp, #0x50
100000ba8:     	ret
100000bac:     	ldr	x9, [sp, #0x20]
; review-eng/m.rs:6
100000bb0:     	ldur	x8, [x29, #-0x18]
100000bb4:     	str	x8, [sp, #0x10]
100000bb8:     	subs	x8, x8, x9
100000bbc:     	b.hs	0x100000bd8 <m::wh+0x74>
100000bc0:     	b	0x100000bc4 <m::wh+0x60>
100000bc4:     	ldr	x8, [sp, #0x18]
100000bc8:     	ldr	x9, [sp, #0x10]
; review-eng/m.rs:6
100000bcc:     	ldr	w8, [x8, x9, lsl #2]
100000bd0:     	cbnz	w8, 0x100000bec <m::wh+0x88>
100000bd4:     	b	0x100000b9c <m::wh+0x38>
100000bd8:     	ldr	x1, [sp, #0x20]
100000bdc:     	ldr	x0, [sp, #0x10]
; review-eng/m.rs:6
100000be0:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000be4:     	add	x2, x2, #0x70
100000be8:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
100000bec:     	ldur	x9, [x29, #-0x18]
100000bf0:     	add	x8, x9, #0x1
100000bf4:     	str	x8, [sp, #0x8]
100000bf8:     	subs	x8, x8, x9
100000bfc:     	b.lo	0x100000c10 <m::wh+0xac>
100000c00:     	b	0x100000c04 <m::wh+0xa0>
100000c04:     	ldr	x8, [sp, #0x8]
; review-eng/m.rs:6
100000c08:     	stur	x8, [x29, #-0x18]
100000c0c:     	b	0x100000b88 <m::wh+0x24>
100000c10:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000c14:     	add	x0, x0, #0x88
100000c18:     	bl	0x100035ddc <core::panicking::panic_const::panic_const_add_overflow>

0000000100000c1c <m::big>:
; m::big():
; review-eng/m.rs:8
100000c1c:     	sub	sp, sp, #0x30
100000c20:     	mov.d	v0[0], x0
100000c24:     	mov.d	v0[1], x1
100000c28:     	str	w2, [sp, #0x8]
100000c2c:     	str	q0, [sp, #0x10]
100000c30:     	strb	w2, [sp, #0x2f]
100000c34:     	subs	x8, x0, #0x3e8
100000c38:     	cset	w8, hi
100000c3c:     	subs	x9, x1, #0x0
100000c40:     	cset	w9, hi
100000c44:     	subs	x10, x1, #0x0
100000c48:     	csel	w8, w8, w9, eq
100000c4c:     	tbnz	w8, #0x0, 0x100000c5c <m::big+0x40>
100000c50:     	b	0x100000c54 <m::big+0x38>
100000c54:     	str	wzr, [sp, #0xc]
100000c58:     	b	0x100000c74 <m::big+0x58>
100000c5c:     	ldr	w8, [sp, #0x8]
; review-eng/m.rs:8
100000c60:     	tbz	w8, #0x0, 0x100000c54 <m::big+0x38>
100000c64:     	b	0x100000c68 <m::big+0x4c>
100000c68:     	mov	w8, #0x1                ; =1
100000c6c:     	str	w8, [sp, #0xc]
100000c70:     	b	0x100000c74 <m::big+0x58>
100000c74:     	ldr	w0, [sp, #0xc]
100000c78:     	add	sp, sp, #0x30
100000c7c:     	ret

0000000100000c80 <m::ovf>:
; m::ovf():
; review-eng/m.rs:9
100000c80:     	sub	sp, sp, #0x30
100000c84:     	stp	x29, x30, [sp, #0x20]
100000c88:     	add	x29, sp, #0x20
100000c8c:     	str	w1, [sp, #0xc]
100000c90:     	stur	w0, [x29, #-0x8]
100000c94:     	stur	w1, [x29, #-0x4]
100000c98:     	adds	w8, w0, #0x1
100000c9c:     	str	w8, [sp, #0x10]
100000ca0:     	cset	w8, vs
100000ca4:     	tbnz	w8, #0x0, 0x100000cc0 <m::ovf+0x40>
100000ca8:     	b	0x100000cac <m::ovf+0x2c>
100000cac:     	ldr	w8, [sp, #0x10]
100000cb0:     	ldr	w9, [sp, #0xc]
; review-eng/m.rs:9
100000cb4:     	subs	w8, w8, w9
100000cb8:     	b.gt	0x100000cd4 <m::ovf+0x54>
100000cbc:     	b	0x100000ccc <m::ovf+0x4c>
100000cc0:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000cc4:     	add	x0, x0, #0xa0
100000cc8:     	bl	0x100035ddc <core::panicking::panic_const::panic_const_add_overflow>
100000ccc:     	stur	wzr, [x29, #-0xc]
100000cd0:     	b	0x100000cf0 <m::ovf+0x70>
100000cd4:     	ldr	w8, [sp, #0xc]
; review-eng/m.rs:9
100000cd8:     	subs	w8, w8, #0x0
100000cdc:     	b.le	0x100000ccc <m::ovf+0x4c>
100000ce0:     	b	0x100000ce4 <m::ovf+0x64>
100000ce4:     	mov	w8, #0x1                ; =1
100000ce8:     	stur	w8, [x29, #-0xc]
100000cec:     	b	0x100000cf0 <m::ovf+0x70>
100000cf0:     	ldur	w0, [x29, #-0xc]
100000cf4:     	ldp	x29, x30, [sp, #0x20]
100000cf8:     	add	sp, sp, #0x30
100000cfc:     	ret

0000000100000d00 <m::beta>:
; m::beta():
; review-eng/m.rs:3
100000d00:     	sub	sp, sp, #0x50
100000d04:     	stp	x29, x30, [sp, #0x40]
100000d08:     	add	x29, sp, #0x40
100000d0c:     	str	x0, [sp, #0x8]
100000d10:     	str	x1, [sp, #0x10]
100000d14:     	str	x2, [sp, #0x18]
100000d18:     	stur	x0, [x29, #-0x18]
100000d1c:     	stur	x1, [x29, #-0x10]
100000d20:     	stur	x2, [x29, #-0x8]
100000d24:     	subs	x8, x2, x1
100000d28:     	b.hs	0x100000d48 <m::beta+0x48>
100000d2c:     	b	0x100000d30 <m::beta+0x30>
100000d30:     	ldr	x8, [sp, #0x8]
100000d34:     	ldr	x9, [sp, #0x18]
; review-eng/m.rs:3
100000d38:     	ldr	w8, [x8, x9, lsl #2]
100000d3c:     	subs	w8, w8, #0x0
100000d40:     	b.gt	0x100000d68 <m::beta+0x68>
100000d44:     	b	0x100000d5c <m::beta+0x5c>
100000d48:     	ldr	x1, [sp, #0x10]
100000d4c:     	ldr	x0, [sp, #0x18]
; review-eng/m.rs:3
100000d50:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000d54:     	add	x2, x2, #0xb8
100000d58:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
100000d5c:     	mov	w8, #0x7                ; =7
100000d60:     	stur	w8, [x29, #-0x1c]
100000d64:     	b	0x100000dd8 <m::beta+0xd8>
100000d68:     	ldr	x9, [sp, #0x18]
; review-eng/m.rs:3
100000d6c:     	add	x8, x9, #0x1
100000d70:     	str	x8, [sp]
100000d74:     	subs	x8, x8, x9
100000d78:     	b.lo	0x100000d94 <m::beta+0x94>
100000d7c:     	b	0x100000d80 <m::beta+0x80>
100000d80:     	ldr	x8, [sp]
100000d84:     	ldr	x9, [sp, #0x10]
; review-eng/m.rs:3
100000d88:     	subs	x8, x8, x9
100000d8c:     	b.lo	0x100000da0 <m::beta+0xa0>
100000d90:     	b	0x100000db8 <m::beta+0xb8>
100000d94:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000d98:     	add	x0, x0, #0xd0
100000d9c:     	bl	0x100035ddc <core::panicking::panic_const::panic_const_add_overflow>
100000da0:     	ldr	x8, [sp, #0x8]
100000da4:     	ldr	x9, [sp]
; review-eng/m.rs:3
100000da8:     	ldr	w8, [x8, x9, lsl #2]
100000dac:     	subs	w8, w8, #0xa
100000db0:     	b.lt	0x100000dcc <m::beta+0xcc>
100000db4:     	b	0x100000d5c <m::beta+0x5c>
100000db8:     	ldr	x1, [sp, #0x10]
100000dbc:     	ldr	x0, [sp]
; review-eng/m.rs:3
100000dc0:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000dc4:     	add	x2, x2, #0xe8
100000dc8:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
100000dcc:     	mov	w8, #0x1                ; =1
100000dd0:     	stur	w8, [x29, #-0x1c]
100000dd4:     	b	0x100000dd8 <m::beta+0xd8>
100000dd8:     	ldur	w0, [x29, #-0x1c]
100000ddc:     	ldp	x29, x30, [sp, #0x40]
100000de0:     	add	sp, sp, #0x50
100000de4:     	ret

0000000100000de8 <m::mac2>:
; m::mac2():
; review-eng/m.rs:5
100000de8:     	sub	sp, sp, #0x20
100000dec:     	str	w0, [sp, #0xc]
100000df0:     	str	w1, [sp, #0x10]
100000df4:     	str	w0, [sp, #0x18]
100000df8:     	str	w1, [sp, #0x1c]
; review-eng/m.rs:4
100000dfc:     	subs	w8, w0, #0x0
100000e00:     	b.gt	0x100000e18 <m::mac2+0x30>
100000e04:     	b	0x100000e08 <m::mac2+0x20>
100000e08:     	ldr	w8, [sp, #0x10]
; review-eng/m.rs:5
100000e0c:     	subs	w8, w8, #0x5
100000e10:     	b.eq	0x100000e28 <m::mac2+0x40>
100000e14:     	b	0x100000e34 <m::mac2+0x4c>
100000e18:     	ldr	w8, [sp, #0xc]
; review-eng/m.rs:4
100000e1c:     	subs	w8, w8, #0xa
100000e20:     	b.ge	0x100000e08 <m::mac2+0x20>
100000e24:     	b	0x100000e28 <m::mac2+0x40>
; review-eng/m.rs:5
100000e28:     	mov	w8, #0x3                ; =3
100000e2c:     	str	w8, [sp, #0x14]
100000e30:     	b	0x100000e40 <m::mac2+0x58>
100000e34:     	mov	w8, #0x4                ; =4
100000e38:     	str	w8, [sp, #0x14]
100000e3c:     	b	0x100000e40 <m::mac2+0x58>
100000e40:     	ldr	w0, [sp, #0x14]
100000e44:     	add	sp, sp, #0x20
100000e48:     	ret

0000000100000e4c <m::main>:
; m::main():
; review-eng/m.rs:10
100000e4c:     	stp	x28, x27, [sp, #-0x20]!
100000e50:     	stp	x29, x30, [sp, #0x10]
100000e54:     	add	x29, sp, #0x10
100000e58:     	sub	sp, sp, #0x2b0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:317
100000e5c:     	add	x8, sp, #0x160
100000e60:     	str	x8, [sp, #0xc0]
100000e64:     	mov	w8, #0x4                ; =4
100000e68:     	mov	x0, x8
100000e6c:     	mov	w8, #0x10               ; =16
100000e70:     	mov	x1, x8
100000e74:     	bl	0x100001530 <alloc::boxed::box_new_uninit>
100000e78:     	str	x0, [sp, #0xc8]
100000e7c:     	str	x0, [sp, #0xd0]
; review-eng/m.rs:11
100000e80:     	and	x8, x0, #0x3
100000e84:     	cbnz	x8, 0x100000ea0 <m::main+0x54>
100000e88:     	b	0x100000e8c <m::main+0x40>
100000e8c:     	ldr	x8, [sp, #0xc8]
; review-eng/m.rs:11
100000e90:     	subs	x8, x8, #0x0
100000e94:     	cset	w8, eq
100000e98:     	tbz	w8, #0x0, 0x100000eb8 <m::main+0x6c>
100000e9c:     	b	0x100000f84 <m::main+0x138>
100000ea0:     	ldr	x1, [sp, #0xd0]
; review-eng/m.rs:11
100000ea4:     	mov	w8, #0x4                ; =4
100000ea8:     	mov	x0, x8
100000eac:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000eb0:     	add	x2, x2, #0x100
100000eb4:     	bl	0x100035c78 <core::panicking::panic_misaligned_pointer_dereference>
100000eb8:     	ldr	x8, [sp, #0xc8]
; review-eng/m.rs:11
100000ebc:     	mov	w9, #0x1                ; =1
100000ec0:     	str	w9, [x8]
100000ec4:     	mov	w9, #0x2                ; =2
100000ec8:     	str	w9, [x8, #0x4]
100000ecc:     	str	wzr, [x8, #0x8]
100000ed0:     	mov	w9, #0x4                ; =4
100000ed4:     	str	w9, [x8, #0xc]
100000ed8:     	mov	x9, x8
100000edc:     	stur	x9, [x29, #-0x60]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:265
100000ee0:     	mov	x9, x8
100000ee4:     	stur	x9, [x29, #-0x58]
100000ee8:     	mov	w9, #0x4                ; =4
100000eec:     	mov	x1, x9
100000ef0:     	str	x1, [sp, #0xa0]
100000ef4:     	stur	x1, [x29, #-0x50]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/slice.rs:482
100000ef8:     	stur	x1, [x29, #-0x48]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/slice.rs:483
100000efc:     	mov	x9, x8
100000f00:     	stur	x9, [x29, #-0x40]
100000f04:     	stur	x1, [x29, #-0x38]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:1675
100000f08:     	mov	x9, x8
100000f0c:     	stur	x9, [x29, #-0x30]
100000f10:     	stur	x1, [x29, #-0x28]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/slice.rs:484
100000f14:     	stur	x8, [x29, #-0x20]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:1199
100000f18:     	mov	x0, x1
100000f1c:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000f20:     	add	x2, x2, #0x40
100000f24:     	bl	0x10000160c <<alloc::vec::Vec<_, _>>::from_raw_parts_in::precondition_check>
100000f28:     	ldr	x0, [sp, #0xc8]
100000f2c:     	ldr	x8, [sp, #0xa0]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mut_ptr.rs:32
100000f30:     	mov	x9, x0
100000f34:     	stur	x9, [x29, #-0x18]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/niche_types.rs:42
100000f38:     	stur	x8, [x29, #-0x68]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ub_checks.rs:78
100000f3c:     	adrp	x1, 0x100044000 <dyld_stub_binder+0x100044000>
100000f40:     	add	x1, x1, #0x58
100000f44:     	bl	0x1000015b4 <<core::ptr::non_null::NonNull<_>>::new_unchecked::precondition_check>
100000f48:     	ldr	x9, [sp, #0xc8]
100000f4c:     	ldr	x8, [sp, #0xa0]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:598
100000f50:     	ldur	x10, [x29, #-0x68]
100000f54:     	add	x0, sp, #0xf0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:1204
100000f58:     	str	x10, [sp, #0xf0]
100000f5c:     	str	x9, [sp, #0xf8]
100000f60:     	str	x8, [sp, #0x100]
100000f64:     	add	x8, sp, #0xd8
100000f68:     	str	x8, [sp, #0xa8]
; review-eng/m.rs:11
100000f6c:     	bl	0x1000009dc <core::hint::black_box::<alloc::vec::Vec<i32>>>
100000f70:     	ldr	x0, [sp, #0xa8]
; review-eng/m.rs:12
100000f74:     	bl	0x10000169c <<alloc::vec::Vec<i32> as core::ops::deref::Deref>::deref>
100000f78:     	str	x0, [sp, #0xb0]
100000f7c:     	str	x1, [sp, #0xb8]
100000f80:     	b	0x100000fac <m::main+0x160>
; review-eng/m.rs:11
100000f84:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100000f88:     	add	x0, x0, #0x100
100000f8c:     	bl	0x100035c5c <core::panicking::panic_null_pointer_dereference>
; review-eng/m.rs:13
100000f90:     	add	x0, sp, #0xd8
100000f94:     	bl	0x10000095c <core::ptr::drop_glue::<alloc::vec::Vec<i32>>>
100000f98:     	b	0x1000012b8 <m::main+0x46c>
100000f9c:     	stur	x0, [x29, #-0x78]
100000fa0:     	mov	x8, x1
100000fa4:     	stur	w8, [x29, #-0x70]
100000fa8:     	b	0x100000f90 <m::main+0x144>
; review-eng/m.rs:12
100000fac:     	mov	w8, #0x1                ; =1
100000fb0:     	mov	x0, x8
100000fb4:     	bl	0x100000a2c <core::hint::black_box::<usize>>
100000fb8:     	str	x0, [sp, #0x98]
100000fbc:     	b	0x100000fc0 <m::main+0x174>
100000fc0:     	ldr	x2, [sp, #0x98]
100000fc4:     	ldr	x1, [sp, #0xb8]
100000fc8:     	ldr	x0, [sp, #0xb0]
; review-eng/m.rs:12
100000fcc:     	bl	0x100000d00 <m::beta>
100000fd0:     	str	w0, [sp, #0x94]
100000fd4:     	b	0x100000fd8 <m::main+0x18c>
100000fd8:     	ldr	w8, [sp, #0x94]
; review-eng/m.rs:12
100000fdc:     	str	w8, [sp, #0x140]
100000fe0:     	mov	w0, #0x3                ; =3
100000fe4:     	bl	0x100000a48 <core::hint::black_box::<i32>>
100000fe8:     	str	w0, [sp, #0x90]
100000fec:     	b	0x100000ff0 <m::main+0x1a4>
100000ff0:     	mov	w0, #0x5                ; =5
100000ff4:     	bl	0x100000a48 <core::hint::black_box::<i32>>
100000ff8:     	str	w0, [sp, #0x8c]
100000ffc:     	b	0x100001000 <m::main+0x1b4>
100001000:     	ldr	w1, [sp, #0x8c]
100001004:     	ldr	w0, [sp, #0x90]
; review-eng/m.rs:12
100001008:     	bl	0x100000de8 <m::mac2>
10000100c:     	str	w0, [sp, #0x88]
100001010:     	b	0x100001014 <m::main+0x1c8>
100001014:     	ldr	w8, [sp, #0x88]
; review-eng/m.rs:12
100001018:     	str	w8, [sp, #0x144]
10000101c:     	add	x0, sp, #0xd8
100001020:     	bl	0x10000169c <<alloc::vec::Vec<i32> as core::ops::deref::Deref>::deref>
100001024:     	str	x0, [sp, #0x78]
100001028:     	str	x1, [sp, #0x80]
10000102c:     	b	0x100001030 <m::main+0x1e4>
100001030:     	ldr	x1, [sp, #0x80]
100001034:     	ldr	x0, [sp, #0x78]
; review-eng/m.rs:12
100001038:     	bl	0x100000b64 <m::wh>
10000103c:     	str	x0, [sp, #0x70]
100001040:     	b	0x100001044 <m::main+0x1f8>
100001044:     	ldr	x8, [sp, #0x70]
; review-eng/m.rs:12
100001048:     	str	x8, [sp, #0x148]
10000104c:     	fmov	d0, #1.00000000
100001050:     	bl	0x100000a10 <core::hint::black_box::<f64>>
100001054:     	str	d0, [sp, #0x68]
100001058:     	b	0x10000105c <m::main+0x210>
10000105c:     	fmov	d0, #2.00000000
100001060:     	bl	0x100000a10 <core::hint::black_box::<f64>>
100001064:     	str	d0, [sp, #0x60]
100001068:     	b	0x10000106c <m::main+0x220>
10000106c:     	mov	w8, #0x1                ; =1
; review-eng/m.rs:12
100001070:     	and	w0, w8, #0x1
100001074:     	bl	0x1000009f0 <core::hint::black_box::<bool>>
100001078:     	str	w0, [sp, #0x5c]
10000107c:     	b	0x100001080 <m::main+0x234>
100001080:     	ldr	w0, [sp, #0x5c]
100001084:     	ldr	d1, [sp, #0x60]
100001088:     	ldr	d0, [sp, #0x68]
; review-eng/m.rs:12
10000108c:     	bl	0x100000b18 <m::fl>
100001090:     	str	w0, [sp, #0x58]
100001094:     	b	0x100001098 <m::main+0x24c>
100001098:     	ldr	w8, [sp, #0x58]
; review-eng/m.rs:12
10000109c:     	str	w8, [sp, #0x150]
1000010a0:     	mov	w8, #0x5                ; =5
1000010a4:     	mov	x0, x8
1000010a8:     	mov	x1, #0x0                ; =0
1000010ac:     	bl	0x100000a64 <core::hint::black_box::<u128>>
1000010b0:     	str	x0, [sp, #0x48]
1000010b4:     	str	x1, [sp, #0x50]
1000010b8:     	b	0x1000010bc <m::main+0x270>
1000010bc:     	mov	w8, #0x1                ; =1
; review-eng/m.rs:12
1000010c0:     	and	w0, w8, #0x1
1000010c4:     	bl	0x1000009f0 <core::hint::black_box::<bool>>
1000010c8:     	str	w0, [sp, #0x44]
1000010cc:     	b	0x1000010d0 <m::main+0x284>
1000010d0:     	ldr	w2, [sp, #0x44]
1000010d4:     	ldr	x1, [sp, #0x50]
1000010d8:     	ldr	x0, [sp, #0x48]
; review-eng/m.rs:12
1000010dc:     	bl	0x100000c1c <m::big>
1000010e0:     	str	w0, [sp, #0x40]
1000010e4:     	b	0x1000010e8 <m::main+0x29c>
1000010e8:     	ldr	w8, [sp, #0x40]
; review-eng/m.rs:12
1000010ec:     	str	w8, [sp, #0x154]
1000010f0:     	mov	w0, #0x1                ; =1
1000010f4:     	bl	0x100000a48 <core::hint::black_box::<i32>>
1000010f8:     	str	w0, [sp, #0x3c]
1000010fc:     	b	0x100001100 <m::main+0x2b4>
100001100:     	mov	w0, #0x2                ; =2
100001104:     	bl	0x100000a48 <core::hint::black_box::<i32>>
100001108:     	str	w0, [sp, #0x38]
10000110c:     	b	0x100001110 <m::main+0x2c4>
100001110:     	ldr	w1, [sp, #0x38]
100001114:     	ldr	w0, [sp, #0x3c]
; review-eng/m.rs:12
100001118:     	bl	0x100000c80 <m::ovf>
10000111c:     	str	w0, [sp, #0x34]
100001120:     	b	0x100001124 <m::main+0x2d8>
100001124:     	ldr	w8, [sp, #0x34]
; review-eng/m.rs:12
100001128:     	str	w8, [sp, #0x158]
10000112c:     	mov	w8, #0x0                ; =0
100001130:     	and	w0, w8, #0x1
100001134:     	bl	0x1000009f0 <core::hint::black_box::<bool>>
100001138:     	str	w0, [sp, #0x30]
10000113c:     	b	0x100001140 <m::main+0x2f4>
100001140:     	ldr	w8, [sp, #0x30]
; review-eng/m.rs:12
100001144:     	tbnz	w8, #0x0, 0x100001154 <m::main+0x308>
100001148:     	b	0x10000114c <m::main+0x300>
10000114c:     	str	wzr, [sp, #0x15c]
100001150:     	b	0x100001168 <m::main+0x31c>
100001154:     	add	x0, sp, #0xd8
100001158:     	bl	0x10000169c <<alloc::vec::Vec<i32> as core::ops::deref::Deref>::deref>
10000115c:     	str	x0, [sp, #0x20]
100001160:     	str	x1, [sp, #0x28]
100001164:     	b	0x1000011b0 <m::main+0x364>
100001168:     	add	x8, sp, #0x140
10000116c:     	str	x8, [sp, #0x108]
100001170:     	add	x8, sp, #0x144
100001174:     	str	x8, [sp, #0x110]
100001178:     	add	x8, sp, #0x148
10000117c:     	str	x8, [sp, #0x118]
100001180:     	add	x8, sp, #0x150
100001184:     	str	x8, [sp, #0x120]
100001188:     	add	x8, sp, #0x154
10000118c:     	str	x8, [sp, #0x128]
100001190:     	add	x8, sp, #0x158
100001194:     	str	x8, [sp, #0x130]
100001198:     	add	x8, sp, #0x15c
10000119c:     	str	x8, [sp, #0x138]
1000011a0:     	ldr	x0, [sp, #0x108]
1000011a4:     	sub	x8, x29, #0xe8
1000011a8:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
1000011ac:     	b	0x1000011d4 <m::main+0x388>
1000011b0:     	ldr	x1, [sp, #0x28]
1000011b4:     	ldr	x0, [sp, #0x20]
; review-eng/m.rs:12
1000011b8:     	mov	x2, #0x0                ; =0
1000011bc:     	bl	0x1000012c0 <m::alpha>
1000011c0:     	str	w0, [sp, #0x1c]
1000011c4:     	b	0x1000011c8 <m::main+0x37c>
1000011c8:     	ldr	w8, [sp, #0x1c]
; review-eng/m.rs:12
1000011cc:     	str	w8, [sp, #0x15c]
1000011d0:     	b	0x100001168 <m::main+0x31c>
1000011d4:     	ldr	x0, [sp, #0x110]
1000011d8:     	sub	x8, x29, #0xd8
1000011dc:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
1000011e0:     	b	0x1000011e4 <m::main+0x398>
1000011e4:     	ldr	x0, [sp, #0x118]
1000011e8:     	sub	x8, x29, #0xc8
1000011ec:     	bl	0x100000888 <<core::fmt::rt::Argument>::new_display::<usize>>
1000011f0:     	b	0x1000011f4 <m::main+0x3a8>
1000011f4:     	ldr	x0, [sp, #0x120]
1000011f8:     	sub	x8, x29, #0xb8
1000011fc:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
100001200:     	b	0x100001204 <m::main+0x3b8>
100001204:     	ldr	x0, [sp, #0x128]
100001208:     	sub	x8, x29, #0xa8
10000120c:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
100001210:     	b	0x100001214 <m::main+0x3c8>
100001214:     	ldr	x0, [sp, #0x130]
100001218:     	sub	x8, x29, #0x98
10000121c:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
100001220:     	b	0x100001224 <m::main+0x3d8>
100001224:     	ldr	x0, [sp, #0x138]
100001228:     	sub	x8, x29, #0x88
10000122c:     	bl	0x1000008b4 <<core::fmt::rt::Argument>::new_display::<i32>>
100001230:     	b	0x100001234 <m::main+0x3e8>
100001234:     	ldr	x8, [sp, #0xc0]
; review-eng/m.rs:12
100001238:     	ldur	q0, [x29, #-0xe8]
10000123c:     	add	x1, sp, #0x160
100001240:     	str	q0, [x8]
100001244:     	ldur	q0, [x29, #-0xd8]
100001248:     	str	q0, [x8, #0x10]
10000124c:     	ldur	q0, [x29, #-0xc8]
100001250:     	str	q0, [x8, #0x20]
100001254:     	ldur	q0, [x29, #-0xb8]
100001258:     	str	q0, [x8, #0x30]
10000125c:     	ldur	q0, [x29, #-0xa8]
100001260:     	str	q0, [x8, #0x40]
100001264:     	ldur	q0, [x29, #-0x98]
100001268:     	str	q0, [x8, #0x50]
10000126c:     	ldur	q0, [x29, #-0x88]
100001270:     	str	q0, [x8, #0x60]
100001274:     	adrp	x0, 0x100037000 <GCC_except_table618+0x4>
100001278:     	add	x0, x0, #0x75f
10000127c:     	bl	0x1000008e0 <<core::fmt::Arguments>::new::<22, 7>>
100001280:     	str	x0, [sp, #0x8]
100001284:     	str	x1, [sp, #0x10]
100001288:     	b	0x10000128c <m::main+0x440>
10000128c:     	ldr	x1, [sp, #0x10]
100001290:     	ldr	x0, [sp, #0x8]
; review-eng/m.rs:12
100001294:     	bl	0x10001bf70 <std::io::stdio::_print>
100001298:     	b	0x10000129c <m::main+0x450>
; review-eng/m.rs:13
10000129c:     	add	x0, sp, #0xd8
1000012a0:     	bl	0x10000095c <core::ptr::drop_glue::<alloc::vec::Vec<i32>>>
1000012a4:     	add	sp, sp, #0x2b0
1000012a8:     	ldp	x29, x30, [sp, #0x10]
1000012ac:     	ldp	x28, x27, [sp], #0x20
1000012b0:     	ret
; review-eng/m.rs:10
1000012b4:     	bl	0x100035ae8 <core::panicking::panic_in_cleanup>
1000012b8:     	ldur	x0, [x29, #-0x78]
1000012bc:     	bl	0x100035e84 <dyld_stub_binder+0x100035e84>

00000001000012c0 <m::alpha>:
; m::alpha():
; review-eng/m.rs:2
1000012c0:     	sub	sp, sp, #0x50
1000012c4:     	stp	x29, x30, [sp, #0x40]
1000012c8:     	add	x29, sp, #0x40
1000012cc:     	str	x0, [sp, #0x8]
1000012d0:     	str	x1, [sp, #0x10]
1000012d4:     	str	x2, [sp, #0x18]
1000012d8:     	stur	x0, [x29, #-0x18]
1000012dc:     	stur	x1, [x29, #-0x10]
1000012e0:     	stur	x2, [x29, #-0x8]
1000012e4:     	subs	x8, x2, x1
1000012e8:     	b.hs	0x100001308 <m::alpha+0x48>
1000012ec:     	b	0x1000012f0 <m::alpha+0x30>
1000012f0:     	ldr	x8, [sp, #0x8]
1000012f4:     	ldr	x9, [sp, #0x18]
; review-eng/m.rs:2
1000012f8:     	ldr	w8, [x8, x9, lsl #2]
1000012fc:     	subs	w8, w8, #0x0
100001300:     	b.gt	0x100001328 <m::alpha+0x68>
100001304:     	b	0x10000131c <m::alpha+0x5c>
100001308:     	ldr	x1, [sp, #0x10]
10000130c:     	ldr	x0, [sp, #0x18]
; review-eng/m.rs:2
100001310:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100001314:     	add	x2, x2, #0x118
100001318:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
10000131c:     	mov	w8, #0x7                ; =7
100001320:     	stur	w8, [x29, #-0x1c]
100001324:     	b	0x100001398 <m::alpha+0xd8>
100001328:     	ldr	x9, [sp, #0x18]
; review-eng/m.rs:2
10000132c:     	add	x8, x9, #0x1
100001330:     	str	x8, [sp]
100001334:     	subs	x8, x8, x9
100001338:     	b.lo	0x100001354 <m::alpha+0x94>
10000133c:     	b	0x100001340 <m::alpha+0x80>
100001340:     	ldr	x8, [sp]
100001344:     	ldr	x9, [sp, #0x10]
; review-eng/m.rs:2
100001348:     	subs	x8, x8, x9
10000134c:     	b.lo	0x100001360 <m::alpha+0xa0>
100001350:     	b	0x100001378 <m::alpha+0xb8>
100001354:     	adrp	x0, 0x100044000 <dyld_stub_binder+0x100044000>
100001358:     	add	x0, x0, #0x130
10000135c:     	bl	0x100035ddc <core::panicking::panic_const::panic_const_add_overflow>
100001360:     	ldr	x8, [sp, #0x8]
100001364:     	ldr	x9, [sp]
; review-eng/m.rs:2
100001368:     	ldr	w8, [x8, x9, lsl #2]
10000136c:     	subs	w8, w8, #0xa
100001370:     	b.lt	0x10000138c <m::alpha+0xcc>
100001374:     	b	0x10000131c <m::alpha+0x5c>
100001378:     	ldr	x1, [sp, #0x10]
10000137c:     	ldr	x0, [sp]
; review-eng/m.rs:2
100001380:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100001384:     	add	x2, x2, #0x148
100001388:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
10000138c:     	mov	w8, #0x1                ; =1
100001390:     	stur	w8, [x29, #-0x1c]
100001394:     	b	0x100001398 <m::alpha+0xd8>
100001398:     	ldur	w0, [x29, #-0x1c]
10000139c:     	ldp	x29, x30, [sp, #0x40]
1000013a0:     	add	sp, sp, #0x50
1000013a4:     	ret

0000000100024b7c <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100024b7c:     	stp	x29, x30, [sp, #-0x10]!
100024b80:     	mov	x29, sp
100024b84:     	mov	x8, x1
100024b88:     	cbz	x1, 0x100024ba0 <object::read::archive::parse_u64_digits+0x24>
100024b8c:     	ldrb	w9, [x0]
100024b90:     	cmp	w9, #0x20
100024b94:     	b.ne	0x100024bb0 <object::read::archive::parse_u64_digits+0x34>
100024b98:     	mov	x9, #0x0                ; =0
100024b9c:     	b	0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024ba0:     	sub	w9, w2, #0x2
100024ba4:     	cmp	w9, #0x23
100024ba8:     	b.lo	0x100024bbc <object::read::archive::parse_u64_digits+0x40>
100024bac:     	b	0x100024ca0 <object::read::archive::parse_u64_digits+0x124>
100024bb0:     	sub	w9, w2, #0x2
100024bb4:     	cmp	w9, #0x22
100024bb8:     	b.hi	0x100024c94 <object::read::archive::parse_u64_digits+0x118>
100024bbc:     	mov	w10, w2
100024bc0:     	cmp	w2, #0xa
100024bc4:     	b.ls	0x100024c2c <object::read::archive::parse_u64_digits+0xb0>
100024bc8:     	mov	x11, #0x0               ; =0
100024bcc:     	mov	x1, x11
100024bd0:     	cbz	x8, 0x100024c7c <object::read::archive::parse_u64_digits+0x100>
100024bd4:     	ldrb	w9, [x0], #0x1
100024bd8:     	cmp	w9, #0x20
100024bdc:     	b.eq	0x100024c7c <object::read::archive::parse_u64_digits+0x100>
100024be0:     	sub	w11, w9, #0x41
100024be4:     	and	w11, w11, #0xffffffdf
100024be8:     	add	w11, w11, #0xa
100024bec:     	sub	w12, w9, #0x30
100024bf0:     	cmp	w9, #0x39
100024bf4:     	csel	w11, w11, w12, hi
100024bf8:     	cmp	w11, w2
100024bfc:     	b.hs	0x100024c84 <object::read::archive::parse_u64_digits+0x108>
100024c00:     	mov	x9, #0x0                ; =0
100024c04:     	umulh	x12, x1, x10
100024c08:     	cmp	xzr, x12
100024c0c:     	cset	w13, ne
100024c10:     	mul	x12, x1, x10
100024c14:     	adds	x11, x12, w11, uxtw
100024c18:     	cset	w12, hs
100024c1c:     	tbnz	w13, #0x0, 0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024c20:     	sub	x8, x8, #0x1
100024c24:     	tbz	w12, #0x0, 0x100024bcc <object::read::archive::parse_u64_digits+0x50>
100024c28:     	b	0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024c2c:     	mov	x11, #0x0               ; =0
100024c30:     	mov	x1, x11
100024c34:     	cbz	x8, 0x100024c7c <object::read::archive::parse_u64_digits+0x100>
100024c38:     	ldrb	w9, [x0], #0x1
100024c3c:     	cmp	w9, #0x20
100024c40:     	b.eq	0x100024c7c <object::read::archive::parse_u64_digits+0x100>
100024c44:     	sub	w11, w9, #0x30
100024c48:     	cmp	w11, w2
100024c4c:     	b.hs	0x100024c84 <object::read::archive::parse_u64_digits+0x108>
100024c50:     	mov	x9, #0x0                ; =0
100024c54:     	umulh	x12, x1, x10
100024c58:     	cmp	xzr, x12
100024c5c:     	cset	w13, ne
100024c60:     	mul	x12, x1, x10
100024c64:     	adds	x11, x12, w11, uxtw
100024c68:     	cset	w12, hs
100024c6c:     	tbnz	w13, #0x0, 0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024c70:     	sub	x8, x8, #0x1
100024c74:     	tbz	w12, #0x0, 0x100024c30 <object::read::archive::parse_u64_digits+0xb4>
100024c78:     	b	0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024c7c:     	mov	w9, #0x1                ; =1
100024c80:     	b	0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024c84:     	mov	x9, #0x0                ; =0
100024c88:     	mov	x0, x9
100024c8c:     	ldp	x29, x30, [sp], #0x10
100024c90:     	ret
100024c94:     	ldrb	w8, [x0]
100024c98:     	cmp	w8, #0x20
100024c9c:     	b.ne	0x100024cac <object::read::archive::parse_u64_digits+0x130>
100024ca0:     	mov	x1, #0x0                ; =0
100024ca4:     	mov	w9, #0x1                ; =1
100024ca8:     	b	0x100024c88 <object::read::archive::parse_u64_digits+0x10c>
100024cac:     	adrp	x0, 0x10003a000 <dyld_stub_binder+0x10003a000>
100024cb0:     	add	x0, x0, #0x80d
100024cb4:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024cb8:     	add	x2, x2, #0x190
100024cbc:     	mov	w1, #0x8f               ; =143
100024cc0:     	bl	0x100035cc8 <core::panicking::panic_fmt>

0000000100024cc4 <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
100024cc4:     	stp	x29, x30, [sp, #-0x10]!
100024cc8:     	mov	x29, sp
100024ccc:     	mov	x9, x0
100024cd0:     	cbz	x1, 0x100024ce0 <object::read::archive::parse_sysv_extended_name+0x1c>
100024cd4:     	ldrb	w8, [x9]
100024cd8:     	cmp	w8, #0x20
100024cdc:     	b.eq	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024ce0:     	mov	x10, #0x0               ; =0
100024ce4:     	mov	w11, #0xa               ; =10
100024ce8:     	cbz	x1, 0x100024d34 <object::read::archive::parse_sysv_extended_name+0x70>
100024cec:     	ldrb	w8, [x9], #0x1
100024cf0:     	cmp	w8, #0x20
100024cf4:     	b.eq	0x100024d34 <object::read::archive::parse_sysv_extended_name+0x70>
100024cf8:     	sub	w8, w8, #0x30
100024cfc:     	cmp	w8, #0x9
100024d00:     	b.hi	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024d04:     	mov	x0, #0x0                ; =0
100024d08:     	umulh	x12, x10, x11
100024d0c:     	cmp	xzr, x12
100024d10:     	cset	w13, ne
100024d14:     	add	x10, x10, x10, lsl #2
100024d18:     	lsl	x10, x10, #1
100024d1c:     	adds	x10, x10, w8, uxtw
100024d20:     	cset	w12, hs
100024d24:     	tbnz	w13, #0x0, 0x100024ee4 <object::read::archive::parse_sysv_extended_name+0x220>
100024d28:     	sub	x1, x1, #0x1
100024d2c:     	tbz	w12, #0x0, 0x100024ce8 <object::read::archive::parse_sysv_extended_name+0x24>
100024d30:     	b	0x100024ee4 <object::read::archive::parse_sysv_extended_name+0x220>
100024d34:     	subs	x1, x3, x10
100024d38:     	b.lo	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024d3c:     	b.ls	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024d40:     	add	x9, x2, x10
100024d44:     	cmp	x1, #0xf
100024d48:     	b.hi	0x100024d78 <object::read::archive::parse_sysv_extended_name+0xb4>
100024d4c:     	mov	x11, x1
100024d50:     	mov	x10, x9
100024d54:     	ldrb	w8, [x10]
100024d58:     	cmp	w8, #0x0
100024d5c:     	ccmp	w8, #0xa, #0x4, ne
100024d60:     	b.eq	0x100024da8 <object::read::archive::parse_sysv_extended_name+0xe4>
100024d64:     	mov	x0, #0x0                ; =0
100024d68:     	add	x10, x10, #0x1
100024d6c:     	subs	x11, x11, #0x1
100024d70:     	b.ne	0x100024d54 <object::read::archive::parse_sysv_extended_name+0x90>
100024d74:     	b	0x100024ee4 <object::read::archive::parse_sysv_extended_name+0x220>
100024d78:     	ldr	q0, [x9]
100024d7c:     	movi.16b	v1, #0xa
100024d80:     	cmeq.16b	v1, v0, v1
100024d84:     	cmeq.16b	v0, v0, #0
100024d88:     	orr.16b	v0, v1, v0
100024d8c:     	shrn.8b	v0, v0, #0x4
100024d90:     	fmov	x8, d0
100024d94:     	ands	x8, x8, #0x8888888888888888
100024d98:     	b.eq	0x100024de0 <object::read::archive::parse_sysv_extended_name+0x11c>
100024d9c:     	rbit	x8, x8
100024da0:     	clz	x8, x8
100024da4:     	add	x10, x9, x8, lsr #2
100024da8:     	sub	x8, x10, x9
100024dac:     	cmp	x8, x1
100024db0:     	b.hs	0x100024f40 <object::read::archive::parse_sysv_extended_name+0x27c>
100024db4:     	ldrb	w10, [x9, x8]
100024db8:     	cmp	w10, #0xa
100024dbc:     	b.ne	0x100024dd8 <object::read::archive::parse_sysv_extended_name+0x114>
100024dc0:     	cbz	x8, 0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024dc4:     	sub	x8, x8, #0x1
100024dc8:     	ldrb	w10, [x9, x8]
100024dcc:     	cmp	w10, #0x2f
100024dd0:     	csel	x0, x9, xzr, eq
100024dd4:     	b	0x100024ee4 <object::read::archive::parse_sysv_extended_name+0x220>
100024dd8:     	mov	x0, x9
100024ddc:     	b	0x100024ee4 <object::read::archive::parse_sysv_extended_name+0x220>
100024de0:     	add	x8, x2, x3
100024de4:     	and	x12, x9, #0xf
100024de8:     	mov	w11, #0x10              ; =16
100024dec:     	sub	x13, x11, x12
100024df0:     	add	x11, x9, x13
100024df4:     	cmp	x1, #0x20
100024df8:     	b.lo	0x100024e68 <object::read::archive::parse_sysv_extended_name+0x1a4>
100024dfc:     	sub	x14, x3, #0x20
100024e00:     	add	x13, x13, x10
100024e04:     	cmp	x13, x14
100024e08:     	b.gt	0x100024e68 <object::read::archive::parse_sysv_extended_name+0x1a4>
100024e0c:     	sub	x11, x8, #0x20
100024e10:     	sub	x10, x10, x12
100024e14:     	add	x10, x2, x10
100024e18:     	add	x10, x10, #0x20
100024e1c:     	movi.16b	v0, #0xa
100024e20:     	mov	x12, x10
100024e24:     	ldr	q1, [x12, #-0x10]!
100024e28:     	ldr	q2, [x10]
100024e2c:     	cmeq.16b	v3, v1, v0
100024e30:     	cmeq.16b	v4, v2, v0
100024e34:     	cmeq.16b	v1, v1, #0
100024e38:     	cmeq.16b	v5, v2, #0
100024e3c:     	orr.16b	v2, v1, v3
100024e40:     	orr.16b	v1, v5, v4
100024e44:     	orr.16b	v3, v1, v2
100024e48:     	umaxp.16b	v3, v3, v3
100024e4c:     	fmov	x13, d3
100024e50:     	cbnz	x13, 0x100024ef0 <object::read::archive::parse_sysv_extended_name+0x22c>
100024e54:     	add	x10, x10, #0x20
100024e58:     	add	x12, x12, #0x20
100024e5c:     	cmp	x12, x11
100024e60:     	b.ls	0x100024e20 <object::read::archive::parse_sysv_extended_name+0x15c>
100024e64:     	sub	x11, x10, #0x10
100024e68:     	sub	x10, x8, #0x10
100024e6c:     	cmp	x11, x10
100024e70:     	b.hi	0x100024ea4 <object::read::archive::parse_sysv_extended_name+0x1e0>
100024e74:     	movi.16b	v0, #0xa
100024e78:     	ldr	q1, [x11]
100024e7c:     	cmeq.16b	v2, v1, v0
100024e80:     	cmeq.16b	v1, v1, #0
100024e84:     	orr.16b	v1, v1, v2
100024e88:     	shrn.8b	v1, v1, #0x4
100024e8c:     	fmov	x12, d1
100024e90:     	ands	x12, x12, #0x8888888888888888
100024e94:     	b.ne	0x100024f14 <object::read::archive::parse_sysv_extended_name+0x250>
100024e98:     	add	x11, x11, #0x10
100024e9c:     	cmp	x11, x10
100024ea0:     	b.ls	0x100024e78 <object::read::archive::parse_sysv_extended_name+0x1b4>
100024ea4:     	cmp	x11, x8
100024ea8:     	b.hs	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024eac:     	ldr	q0, [x8, #-0x10]!
100024eb0:     	movi.16b	v1, #0xa
100024eb4:     	cmeq.16b	v1, v0, v1
100024eb8:     	cmeq.16b	v0, v0, #0
100024ebc:     	orr.16b	v0, v0, v1
100024ec0:     	shrn.8b	v0, v0, #0x4
100024ec4:     	fmov	x10, d0
100024ec8:     	ands	x10, x10, #0x8888888888888888
100024ecc:     	b.eq	0x100024ee0 <object::read::archive::parse_sysv_extended_name+0x21c>
100024ed0:     	rbit	x10, x10
100024ed4:     	clz	x10, x10
100024ed8:     	add	x10, x8, x10, lsr #2
100024edc:     	b	0x100024da8 <object::read::archive::parse_sysv_extended_name+0xe4>
100024ee0:     	mov	x0, #0x0                ; =0
100024ee4:     	mov	x1, x8
100024ee8:     	ldp	x29, x30, [sp], #0x10
100024eec:     	ret
100024ef0:     	shrn.8b	v0, v2, #0x4
100024ef4:     	fmov	x8, d0
100024ef8:     	ands	x8, x8, #0x8888888888888888
100024efc:     	b.eq	0x100024f24 <object::read::archive::parse_sysv_extended_name+0x260>
100024f00:     	rbit	x8, x8
100024f04:     	clz	x8, x8
100024f08:     	add	x8, x10, x8, lsr #2
100024f0c:     	sub	x10, x8, #0x10
100024f10:     	b	0x100024da8 <object::read::archive::parse_sysv_extended_name+0xe4>
100024f14:     	rbit	x8, x12
100024f18:     	clz	x8, x8
100024f1c:     	add	x10, x11, x8, lsr #2
100024f20:     	b	0x100024da8 <object::read::archive::parse_sysv_extended_name+0xe4>
100024f24:     	shrn.8b	v0, v1, #0x4
100024f28:     	fmov	x8, d0
100024f2c:     	and	x8, x8, #0x8888888888888888
100024f30:     	rbit	x8, x8
100024f34:     	clz	x8, x8
100024f38:     	add	x10, x10, x8, lsr #2
100024f3c:     	b	0x100024da8 <object::read::archive::parse_sysv_extended_name+0xe4>
100024f40:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024f44:     	add	x2, x2, #0x1a8
100024f48:     	mov	x0, x8
100024f4c:     	bl	0x100035b00 <core::panicking::panic_bounds_check>
