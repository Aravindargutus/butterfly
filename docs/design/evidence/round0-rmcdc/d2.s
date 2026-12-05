000000010000096c <d::main>:
; d::main():
; rmcdc/d.rs:9
10000096c:     	sub	sp, sp, #0xb0
100000970:     	stp	x24, x23, [sp, #0x70]
100000974:     	stp	x22, x21, [sp, #0x80]
100000978:     	stp	x20, x19, [sp, #0x90]
10000097c:     	stp	x29, x30, [sp, #0xa0]
100000980:     	add	x29, sp, #0xa0
100000984:     	mov	x8, sp
100000988:     	bl	0x10001adf8 <std::env::args>
10000098c:     	mov	w8, #0x1                ; =1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/iter/adapters/map.rs:69
100000990:     	str	x8, [sp, #0x20]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/spec_from_iter_nested.rs:24
100000994:     	mov	x0, sp
100000998:     	bl	0x100000c70 <<core::iter::adapters::map::Map<core::iter::adapters::skip::Skip<std::env::Args>, d::main::{closure#0}> as core::iter::traits::iterator::Iterator>::next>
10000099c:     	tbz	w0, #0x0, 0x100000b58 <d::main+0x1ec>
1000009a0:     	mov	x19, x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:28
1000009a4:     	ldr	x8, [sp, #0x18]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:277
1000009a8:     	ldr	x9, [sp, #0x8]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/const_ptr.rs:729
1000009ac:     	sub	x8, x8, x9
1000009b0:     	lsr	x8, x8, #3
1000009b4:     	mov	x22, #-0x5555555555555556 ; =-6148914691236517206
1000009b8:     	movk	x22, #0xaaab
1000009bc:     	mul	x8, x8, x22
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/iter/adapters/skip.rs:94
1000009c0:     	ldr	x9, [sp, #0x20]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/iter/adapters/skip.rs:95
1000009c4:     	subs	x8, x8, x9
1000009c8:     	csel	x8, xzr, x8, lo
1000009cc:     	mov	w9, #0x3                ; =3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/cmp.rs:1038
1000009d0:     	cmp	x8, #0x3
1000009d4:     	csel	x8, x8, x9, hi
1000009d8:     	add	x23, x8, #0x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:3178
1000009dc:     	lsl	x21, x23, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:99
1000009e0:     	bl	0x1000010e0 <__rustc::__rust_no_alloc_shim_is_unstable_v2>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:101
1000009e4:     	mov	x0, x21
1000009e8:     	mov	w1, #0x4                ; =4
1000009ec:     	bl	0x1000010d0 <__rustc::__rust_alloc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:469
1000009f0:     	cbz	x0, 0x100000b98 <d::main+0x22c>
1000009f4:     	mov	x20, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:1933
1000009f8:     	str	w19, [x0]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/spec_from_iter_nested.rs:36
1000009fc:     	stp	x23, x0, [sp, #0x28]
100000a00:     	mov	w19, #0x1               ; =1
100000a04:     	str	x19, [sp, #0x38]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/spec_from_iter_nested.rs:41
100000a08:     	ldp	q0, q1, [sp]
100000a0c:     	stp	q0, q1, [sp, #0x40]
100000a10:     	ldr	x8, [sp, #0x20]
100000a14:     	str	x8, [sp, #0x60]
100000a18:     	b	0x100000a28 <d::main+0xbc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:1933
100000a1c:     	str	w21, [x20, x19, lsl #2]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:4041
100000a20:     	add	x19, x19, #0x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:2221
100000a24:     	str	x19, [sp, #0x38]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:4030
100000a28:     	add	x0, sp, #0x40
100000a2c:     	bl	0x100000c70 <<core::iter::adapters::map::Map<core::iter::adapters::skip::Skip<std::env::Args>, d::main::{closure#0}> as core::iter::traits::iterator::Iterator>::next>
100000a30:     	cmp	w0, #0x1
100000a34:     	b.ne	0x100000a80 <d::main+0x114>
100000a38:     	mov	x21, x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:619
100000a3c:     	ldr	x8, [sp, #0x28]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:4032
100000a40:     	cmp	x19, x8
100000a44:     	b.ne	0x100000a1c <d::main+0xb0>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:28
100000a48:     	ldr	x8, [sp, #0x58]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:277
100000a4c:     	ldr	x9, [sp, #0x48]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/const_ptr.rs:729
100000a50:     	sub	x8, x8, x9
100000a54:     	lsr	x8, x8, #3
100000a58:     	mul	x8, x8, x22
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/iter/adapters/skip.rs:94
100000a5c:     	ldr	x9, [sp, #0x60]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/iter/adapters/skip.rs:95
100000a60:     	subs	x8, x8, x9
100000a64:     	csel	x8, xzr, x8, lo
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:675
100000a68:     	add	x0, sp, #0x28
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:2428
100000a6c:     	add	x2, x8, #0x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:675
100000a70:     	mov	x1, x19
100000a74:     	bl	0x100031954 <<alloc::raw_vec::RawVecInner<_>>::reserve::do_reserve_and_handle::<alloc::alloc::Global>>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:614
100000a78:     	ldr	x20, [sp, #0x30]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:675
100000a7c:     	b	0x100000a1c <d::main+0xb0>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:118
100000a80:     	ldr	x8, [sp, #0x48]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:28
100000a84:     	ldr	x9, [sp, #0x58]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:825
100000a88:     	subs	x9, x9, x8
100000a8c:     	b.eq	0x100000acc <d::main+0x160>
100000a90:     	mov	x10, #-0x5555555555555556 ; =-6148914691236517206
100000a94:     	movk	x10, #0xaaab
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:556
100000a98:     	umulh	x9, x9, x10
100000a9c:     	lsr	x20, x9, #4
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000aa0:     	add	x21, x8, #0x8
100000aa4:     	b	0x100000ab4 <d::main+0x148>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:825
100000aa8:     	add	x21, x21, #0x18
100000aac:     	subs	x20, x20, #0x1
100000ab0:     	b.eq	0x100000acc <d::main+0x160>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000ab4:     	ldur	x1, [x21, #-0x8]
100000ab8:     	cbz	x1, 0x100000aa8 <d::main+0x13c>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:644
100000abc:     	ldr	x0, [x21]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000ac0:     	mov	w2, #0x1                ; =1
100000ac4:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
100000ac8:     	b	0x100000aa8 <d::main+0x13c>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:203
100000acc:     	ldr	x8, [sp, #0x50]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000ad0:     	cbz	x8, 0x100000ae8 <d::main+0x17c>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:203
100000ad4:     	ldr	x0, [sp, #0x40]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000ad8:     	add	x8, x8, x8, lsl #1
100000adc:     	lsl	x1, x8, #3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000ae0:     	mov	w2, #0x8                ; =8
100000ae4:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/spec_from_iter_nested.rs:42
100000ae8:     	ldp	x21, x20, [sp, #0x28]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/slice/index.rs:272
100000aec:     	cmp	x19, #0x1
100000af0:     	b.eq	0x100000ba8 <d::main+0x23c>
100000af4:     	cmp	x19, #0x3
100000af8:     	b.lo	0x100000bb8 <d::main+0x24c>
; rmcdc/d.rs:9
100000afc:     	ldp	w0, w1, [x20]
100000b00:     	ldr	w2, [x20, #0x8]
100000b04:     	bl	0x100001058 <_decide>
100000b08:     	strb	w0, [sp]
100000b0c:     	mov	x8, sp
; rmcdc/d.rs:9
100000b10:     	adrp	x9, 0x100031000 <<u64 as core::fmt::Debug>::fmt+0xdc>
100000b14:     	add	x9, x9, #0x274
100000b18:     	stp	x8, x9, [sp, #0x40]
100000b1c:     	adrp	x0, 0x100037000 <GCC_except_table569+0x14>
100000b20:     	add	x0, x0, #0x795
100000b24:     	add	x1, sp, #0x40
100000b28:     	bl	0x10001baf0 <std::io::stdio::_print>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000b2c:     	cbz	x21, 0x100000b40 <d::main+0x1d4>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000b30:     	lsl	x1, x21, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000b34:     	mov	x0, x20
100000b38:     	mov	w2, #0x4                ; =4
100000b3c:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
; rmcdc/d.rs:9
100000b40:     	ldp	x29, x30, [sp, #0xa0]
100000b44:     	ldp	x20, x19, [sp, #0x90]
100000b48:     	ldp	x22, x21, [sp, #0x80]
100000b4c:     	ldp	x24, x23, [sp, #0x70]
100000b50:     	add	sp, sp, #0xb0
100000b54:     	ret
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:118
100000b58:     	ldr	x8, [sp, #0x8]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:28
100000b5c:     	ldr	x9, [sp, #0x18]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:825
100000b60:     	subs	x9, x9, x8
100000b64:     	b.ne	0x100000bd0 <d::main+0x264>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:203
100000b68:     	ldr	x8, [sp, #0x10]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000b6c:     	cbz	x8, 0x100000b84 <d::main+0x218>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:203
100000b70:     	ldr	x0, [sp]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000b74:     	add	x8, x8, x8, lsl #1
100000b78:     	lsl	x1, x8, #3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000b7c:     	mov	w2, #0x8                ; =8
100000b80:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/slice/index.rs:272
100000b84:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000b88:     	add	x2, x2, #0x58
100000b8c:     	mov	x0, #0x0                ; =0
100000b90:     	mov	x1, #0x0                ; =0
100000b94:     	bl	0x100035c3c <core::panicking::panic_bounds_check>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:442
100000b98:     	mov	w0, #0x4                ; =4
100000b9c:     	mov	x1, x21
100000ba0:     	bl	0x100035ab0 <alloc::raw_vec::handle_error>
100000ba4:     	b	0x100000bcc <d::main+0x260>
100000ba8:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000bac:     	add	x2, x2, #0x70
100000bb0:     	mov	w0, #0x1                ; =1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/slice/index.rs:272
100000bb4:     	b	0x100000bc4 <d::main+0x258>
100000bb8:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000bbc:     	add	x2, x2, #0x88
100000bc0:     	mov	w0, #0x2                ; =2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/slice/index.rs:272
100000bc4:     	mov	x1, x0
100000bc8:     	bl	0x100035c3c <core::panicking::panic_bounds_check>
100000bcc:     	brk	#0x1
100000bd0:     	mov	x10, #-0x5555555555555556 ; =-6148914691236517206
100000bd4:     	movk	x10, #0xaaab
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/into_iter.rs:556
100000bd8:     	umulh	x9, x9, x10
100000bdc:     	lsr	x19, x9, #4
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000be0:     	add	x20, x8, #0x8
100000be4:     	b	0x100000bf4 <d::main+0x288>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/ptr/mod.rs:825
100000be8:     	add	x20, x20, #0x18
100000bec:     	subs	x19, x19, #0x1
100000bf0:     	b.eq	0x100000b68 <d::main+0x1fc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000bf4:     	ldur	x1, [x20, #-0x8]
100000bf8:     	cbz	x1, 0x100000be8 <d::main+0x27c>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:644
100000bfc:     	ldr	x0, [x20]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000c00:     	mov	w2, #0x1                ; =1
100000c04:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
100000c08:     	b	0x100000be8 <d::main+0x27c>
100000c0c:     	b	0x100000c10 <d::main+0x2a4>
100000c10:     	mov	x19, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/spec_from_iter_nested.rs:43
100000c14:     	mov	x0, sp
100000c18:     	bl	0x100000888 <core::ptr::drop_glue::<core::iter::adapters::map::Map<core::iter::adapters::skip::Skip<std::env::Args>, d::main::{closure#0}>>>
100000c1c:     	mov	x0, x19
100000c20:     	bl	0x100035f64 <dyld_stub_binder+0x100035f64>
100000c24:     	mov	x19, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000c28:     	cbz	x21, 0x100000c50 <d::main+0x2e4>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000c2c:     	lsl	x1, x21, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000c30:     	mov	x0, x20
100000c34:     	b	0x100000c60 <d::main+0x2f4>
100000c38:     	b	0x100000c3c <d::main+0x2d0>
100000c3c:     	mov	x19, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs:4044
100000c40:     	add	x0, sp, #0x40
100000c44:     	bl	0x100000888 <core::ptr::drop_glue::<core::iter::adapters::map::Map<core::iter::adapters::skip::Skip<std::env::Args>, d::main::{closure#0}>>>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000c48:     	ldr	x8, [sp, #0x28]
100000c4c:     	cbnz	x8, 0x100000c58 <d::main+0x2ec>
100000c50:     	mov	x0, x19
100000c54:     	bl	0x100035f64 <dyld_stub_binder+0x100035f64>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000c58:     	lsl	x1, x8, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:644
100000c5c:     	ldr	x0, [sp, #0x30]
; rmcdc/d.rs:9
100000c60:     	mov	w2, #0x4                ; =4
100000c64:     	bl	0x1000010d4 <__rustc::__rust_dealloc>
100000c68:     	mov	x0, x19
100000c6c:     	bl	0x100035f64 <dyld_stub_binder+0x100035f64>

0000000100001058 <_decide>:
; decide():
; rmcdc/d.rs:4
100001058:     	cmp	w0, #0x0
10000105c:     	b.le	0x100001078 <_decide+0x20>
100001060:     	mov	w0, #0x1                ; =1
; rmcdc/d.rs:4
100001064:     	cmp	w1, #0xa
100001068:     	b.lt	0x100001074 <_decide+0x1c>
10000106c:     	cmp	w2, #0x3
100001070:     	b.ne	0x100001088 <_decide+0x30>
; rmcdc/d.rs:8
100001074:     	ret
; rmcdc/d.rs:4
100001078:     	cmp	w2, #0x3
10000107c:     	b.ne	0x100001088 <_decide+0x30>
100001080:     	mov	w0, #0x1                ; =1
; rmcdc/d.rs:8
100001084:     	ret
100001088:     	mov	w0, #0x0                ; =0
; rmcdc/d.rs:8
10000108c:     	ret
