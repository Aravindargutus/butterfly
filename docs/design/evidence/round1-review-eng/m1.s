00000001000008d4 <m::fl>:
; m::fl():
; review-eng/m.rs:7
1000008d4:     	fcmp	d0, d1
1000008d8:     	csel	w0, wzr, w0, hi
1000008dc:     	ret

00000001000008e0 <m::wh>:
; m::wh():
; review-eng/m.rs:6
1000008e0:     	cbz	x1, 0x100000908 <m::wh+0x28>
1000008e4:     	mov	x8, x0
1000008e8:     	mov	x0, #0x0                ; =0
; review-eng/m.rs:6
1000008ec:     	ldr	w9, [x8, x0, lsl #2]
1000008f0:     	cbz	w9, 0x10000090c <m::wh+0x2c>
1000008f4:     	add	x0, x0, #0x1
1000008f8:     	cmp	x1, x0
1000008fc:     	b.ne	0x1000008ec <m::wh+0xc>
100000900:     	mov	x0, x1
; review-eng/m.rs:6
100000904:     	ret
100000908:     	mov	x0, #0x0                ; =0
; review-eng/m.rs:6
10000090c:     	ret

0000000100000910 <m::big>:
; m::big():
; review-eng/m.rs:8
100000910:     	mov	w8, #0x3e8              ; =1000
100000914:     	cmp	x8, x0
100000918:     	ngcs	xzr, x1
10000091c:     	csel	w0, wzr, w2, hs
100000920:     	ret

0000000100000924 <m::ovf>:
; m::ovf():
; review-eng/m.rs:9
100000924:     	add	w8, w0, #0x1
100000928:     	cmp	w8, w1
10000092c:     	ccmp	w1, #0x0, #0x4, gt
100000930:     	cset	w0, gt
100000934:     	ret

0000000100000938 <m::beta>:
; m::beta():
; review-eng/m.rs:3
100000938:     	stp	x29, x30, [sp, #-0x10]!
10000093c:     	mov	x29, sp
100000940:     	cmp	x2, x1
100000944:     	b.hs	0x100000980 <m::beta+0x48>
100000948:     	ldr	w8, [x0, x2, lsl #2]
10000094c:     	cmp	w8, #0x0
100000950:     	b.le	0x100000974 <m::beta+0x3c>
100000954:     	add	x8, x2, #0x1
100000958:     	cmp	x8, x1
10000095c:     	b.hs	0x100000994 <m::beta+0x5c>
100000960:     	ldr	w8, [x0, x8, lsl #2]
100000964:     	cmp	w8, #0xa
100000968:     	mov	w8, #0x7                ; =7
10000096c:     	csinc	w0, w8, wzr, ge
100000970:     	b	0x100000978 <m::beta+0x40>
100000974:     	mov	w0, #0x7                ; =7
; review-eng/m.rs:3
100000978:     	ldp	x29, x30, [sp], #0x10
10000097c:     	ret
100000980:     	adrp	x8, 0x100044000 <dyld_stub_binder+0x100044000>
100000984:     	add	x8, x8, #0x40
100000988:     	mov	x0, x2
10000098c:     	mov	x2, x8
100000990:     	bl	0x100034fc0 <core::panicking::panic_bounds_check>
100000994:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000998:     	add	x2, x2, #0x58
10000099c:     	mov	x0, x8
1000009a0:     	bl	0x100034fc0 <core::panicking::panic_bounds_check>

00000001000009a4 <m::mac2>:
; m::mac2():
; review-eng/m.rs:4
1000009a4:     	cmp	w0, #0x0
1000009a8:     	b.le	0x1000009c8 <m::mac2+0x24>
1000009ac:     	mov	x8, x0
1000009b0:     	mov	w0, #0x3                ; =3
; review-eng/m.rs:4
1000009b4:     	cmp	w8, #0xa
1000009b8:     	b.lt	0x1000009c4 <m::mac2+0x20>
1000009bc:     	cmp	w1, #0x5
1000009c0:     	b.ne	0x1000009d8 <m::mac2+0x34>
; review-eng/m.rs:5
1000009c4:     	ret
1000009c8:     	cmp	w1, #0x5
1000009cc:     	b.ne	0x1000009d8 <m::mac2+0x34>
1000009d0:     	mov	w0, #0x3                ; =3
; review-eng/m.rs:5
1000009d4:     	ret
1000009d8:     	mov	w0, #0x4                ; =4
; review-eng/m.rs:5
1000009dc:     	ret

00000001000009e0 <m::main>:
; m::main():
; review-eng/m.rs:10
1000009e0:     	sub	sp, sp, #0xd0
1000009e4:     	stp	x20, x19, [sp, #0xb0]
1000009e8:     	stp	x29, x30, [sp, #0xc0]
1000009ec:     	add	x29, sp, #0xc0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:99
1000009f0:     	bl	0x100000c68 <__rustc::__rust_no_alloc_shim_is_unstable_v2>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:101
1000009f4:     	mov	w0, #0x10               ; =16
1000009f8:     	mov	w1, #0x4                ; =4
1000009fc:     	bl	0x100000c58 <__rustc::__rust_alloc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:248
100000a00:     	cbz	x0, 0x100000b8c <m::main+0x1ac>
100000a04:     	mov	x8, #0x1                ; =1
100000a08:     	movk	x8, #0x2, lsl #32
100000a0c:     	mov	x9, #0x400000000        ; =17179869184
; review-eng/m.rs:11
100000a10:     	stp	x8, x9, [x0]
100000a14:     	mov	w8, #0x4                ; =4
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000a18:     	stp	x8, x0, [sp, #0x8]
100000a1c:     	str	x8, [sp, #0x18]
100000a20:     	add	x8, sp, #0x8
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:614
100000a24:     	ldp	x0, x1, [sp, #0x10]
100000a28:     	mov	w19, #0x1               ; =1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000a2c:     	str	x19, [sp, #0x40]
100000a30:     	add	x8, sp, #0x40
100000a34:     	ldr	x2, [sp, #0x40]
; review-eng/m.rs:12
100000a38:     	bl	0x100000938 <m::beta>
100000a3c:     	str	w0, [sp, #0x20]
100000a40:     	mov	w8, #0x3                ; =3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000a44:     	str	w8, [sp, #0x40]
100000a48:     	add	x8, sp, #0x40
100000a4c:     	ldr	w0, [sp, #0x40]
100000a50:     	mov	w20, #0x5               ; =5
100000a54:     	str	w20, [sp, #0x40]
100000a58:     	add	x8, sp, #0x40
100000a5c:     	ldr	w1, [sp, #0x40]
; review-eng/m.rs:12
100000a60:     	bl	0x1000009a4 <m::mac2>
100000a64:     	str	w0, [sp, #0x24]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:614
100000a68:     	ldp	x0, x1, [sp, #0x10]
; review-eng/m.rs:12
100000a6c:     	bl	0x1000008e0 <m::wh>
100000a70:     	str	x0, [sp, #0x28]
100000a74:     	mov	x8, #0x3ff0000000000000 ; =4607182418800017408
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000a78:     	str	x8, [sp, #0x40]
100000a7c:     	add	x8, sp, #0x40
100000a80:     	ldr	d0, [sp, #0x40]
100000a84:     	mov	x8, #0x4000000000000000 ; =4611686018427387904
100000a88:     	str	x8, [sp, #0x40]
100000a8c:     	add	x8, sp, #0x40
100000a90:     	ldr	d1, [sp, #0x40]
100000a94:     	strb	w19, [sp, #0x40]
100000a98:     	add	x8, sp, #0x40
100000a9c:     	ldrb	w0, [sp, #0x40]
; review-eng/m.rs:12
100000aa0:     	bl	0x1000008d4 <m::fl>
100000aa4:     	str	w0, [sp, #0x30]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000aa8:     	stp	x20, xzr, [sp, #0x40]
100000aac:     	add	x8, sp, #0x40
100000ab0:     	ldp	x0, x1, [sp, #0x40]
100000ab4:     	strb	w19, [sp, #0x40]
100000ab8:     	add	x8, sp, #0x40
100000abc:     	ldrb	w2, [sp, #0x40]
; review-eng/m.rs:12
100000ac0:     	bl	0x100000910 <m::big>
100000ac4:     	str	w0, [sp, #0x34]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000ac8:     	str	w19, [sp, #0x40]
100000acc:     	add	x8, sp, #0x40
100000ad0:     	ldr	w0, [sp, #0x40]
100000ad4:     	mov	w8, #0x2                ; =2
100000ad8:     	str	w8, [sp, #0x40]
100000adc:     	add	x8, sp, #0x40
100000ae0:     	ldr	w1, [sp, #0x40]
; review-eng/m.rs:12
100000ae4:     	bl	0x100000924 <m::ovf>
100000ae8:     	mov	x8, x0
100000aec:     	mov	w0, #0x0                ; =0
100000af0:     	str	w8, [sp, #0x38]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000af4:     	strb	wzr, [sp, #0x40]
100000af8:     	add	x8, sp, #0x40
100000afc:     	ldrb	w8, [sp, #0x40]
; review-eng/m.rs:12
100000b00:     	cmp	w8, #0x1
100000b04:     	b.ne	0x100000b10 <m::main+0x130>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:614
100000b08:     	ldp	x0, x1, [sp, #0x10]
; review-eng/m.rs:12
100000b0c:     	bl	0x100000bb8 <m::alpha>
100000b10:     	str	w0, [sp, #0x3c]
100000b14:     	add	x8, sp, #0x20
; review-eng/m.rs:12
100000b18:     	adrp	x9, 0x100030000 <<core::bstr::ByteStr as core::fmt::Display>::fmt+0x45c>
100000b1c:     	add	x9, x9, #0x2ac
100000b20:     	stp	x8, x9, [sp, #0x40]
100000b24:     	add	x8, sp, #0x24
100000b28:     	stp	x8, x9, [sp, #0x50]
100000b2c:     	add	x8, sp, #0x28
100000b30:     	adrp	x10, 0x100030000 <<core::bstr::ByteStr as core::fmt::Display>::fmt+0x45c>
100000b34:     	add	x10, x10, #0x660
100000b38:     	stp	x8, x10, [sp, #0x60]
100000b3c:     	add	x8, sp, #0x30
100000b40:     	stp	x8, x9, [sp, #0x70]
100000b44:     	add	x8, sp, #0x34
100000b48:     	stp	x8, x9, [sp, #0x80]
100000b4c:     	add	x8, sp, #0x38
100000b50:     	stp	x8, x9, [sp, #0x90]
100000b54:     	add	x8, sp, #0x3c
100000b58:     	stp	x8, x9, [sp, #0xa0]
100000b5c:     	adrp	x0, 0x100036000 <GCC_except_table487+0xc>
100000b60:     	add	x0, x0, #0xa91
100000b64:     	add	x1, sp, #0x40
100000b68:     	bl	0x10001b438 <std::io::stdio::_print>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:424
100000b6c:     	add	x0, sp, #0x8
100000b70:     	mov	w1, #0x4                ; =4
100000b74:     	mov	w2, #0x4                ; =4
100000b78:     	bl	0x1000252dc <<alloc::raw_vec::RawVecInner>::deallocate>
; review-eng/m.rs:13
100000b7c:     	ldp	x29, x30, [sp, #0xc0]
100000b80:     	ldp	x20, x19, [sp, #0xb0]
100000b84:     	add	sp, sp, #0xd0
100000b88:     	ret
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:250
100000b8c:     	mov	w0, #0x4                ; =4
100000b90:     	mov	w1, #0x10               ; =16
100000b94:     	bl	0x100034e1c <alloc::alloc::handle_alloc_error>
100000b98:     	mov	x19, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:424
100000b9c:     	add	x0, sp, #0x8
100000ba0:     	mov	w1, #0x4                ; =4
100000ba4:     	mov	w2, #0x4                ; =4
100000ba8:     	bl	0x1000252dc <<alloc::raw_vec::RawVecInner>::deallocate>
100000bac:     	mov	x0, x19
100000bb0:     	bl	0x1000352d0 <dyld_stub_binder+0x1000352d0>
; review-eng/m.rs:10
100000bb4:     	bl	0x100034fa8 <core::panicking::panic_in_cleanup>

0000000100000bb8 <m::alpha>:
; m::alpha():
; review-eng/m.rs:2
100000bb8:     	stp	x29, x30, [sp, #-0x10]!
100000bbc:     	mov	x29, sp
100000bc0:     	cbz	x1, 0x100000bf8 <m::alpha+0x40>
100000bc4:     	ldr	w8, [x0]
100000bc8:     	cmp	w8, #0x0
100000bcc:     	b.le	0x100000bec <m::alpha+0x34>
100000bd0:     	cmp	x1, #0x1
100000bd4:     	b.eq	0x100000c08 <m::alpha+0x50>
100000bd8:     	ldr	w8, [x0, #0x4]
100000bdc:     	cmp	w8, #0xa
100000be0:     	mov	w8, #0x7                ; =7
100000be4:     	csinc	w0, w8, wzr, ge
100000be8:     	b	0x100000bf0 <m::alpha+0x38>
100000bec:     	mov	w0, #0x7                ; =7
; review-eng/m.rs:2
100000bf0:     	ldp	x29, x30, [sp], #0x10
100000bf4:     	ret
100000bf8:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000bfc:     	add	x2, x2, #0x70
100000c00:     	mov	x0, #0x0                ; =0
100000c04:     	bl	0x100034fc0 <core::panicking::panic_bounds_check>
100000c08:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000c0c:     	add	x2, x2, #0x88
100000c10:     	mov	w0, #0x1                ; =1
100000c14:     	bl	0x100034fc0 <core::panicking::panic_bounds_check>

0000000100024044 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100024044:     	stp	x29, x30, [sp, #-0x10]!
100024048:     	mov	x29, sp
10002404c:     	mov	x8, x1
100024050:     	cbz	x1, 0x100024068 <object::read::archive::parse_u64_digits+0x24>
100024054:     	ldrb	w9, [x0]
100024058:     	cmp	w9, #0x20
10002405c:     	b.ne	0x100024078 <object::read::archive::parse_u64_digits+0x34>
100024060:     	mov	x9, #0x0                ; =0
100024064:     	b	0x100024150 <object::read::archive::parse_u64_digits+0x10c>
100024068:     	sub	w9, w2, #0x2
10002406c:     	cmp	w9, #0x23
100024070:     	b.lo	0x100024084 <object::read::archive::parse_u64_digits+0x40>
100024074:     	b	0x100024168 <object::read::archive::parse_u64_digits+0x124>
100024078:     	sub	w9, w2, #0x2
10002407c:     	cmp	w9, #0x22
100024080:     	b.hi	0x10002415c <object::read::archive::parse_u64_digits+0x118>
100024084:     	mov	w10, w2
100024088:     	cmp	w2, #0xa
10002408c:     	b.ls	0x1000240f4 <object::read::archive::parse_u64_digits+0xb0>
100024090:     	mov	x11, #0x0               ; =0
100024094:     	mov	x1, x11
100024098:     	cbz	x8, 0x100024144 <object::read::archive::parse_u64_digits+0x100>
10002409c:     	ldrb	w9, [x0], #0x1
1000240a0:     	cmp	w9, #0x20
1000240a4:     	b.eq	0x100024144 <object::read::archive::parse_u64_digits+0x100>
1000240a8:     	sub	w11, w9, #0x41
1000240ac:     	and	w11, w11, #0xffffffdf
1000240b0:     	add	w11, w11, #0xa
1000240b4:     	sub	w12, w9, #0x30
1000240b8:     	cmp	w9, #0x39
1000240bc:     	csel	w11, w11, w12, hi
1000240c0:     	cmp	w11, w2
1000240c4:     	b.hs	0x10002414c <object::read::archive::parse_u64_digits+0x108>
1000240c8:     	mov	x9, #0x0                ; =0
1000240cc:     	umulh	x12, x1, x10
1000240d0:     	cmp	xzr, x12
1000240d4:     	cset	w13, ne
1000240d8:     	mul	x12, x1, x10
1000240dc:     	adds	x11, x12, w11, uxtw
1000240e0:     	cset	w12, hs
1000240e4:     	tbnz	w13, #0x0, 0x100024150 <object::read::archive::parse_u64_digits+0x10c>
1000240e8:     	sub	x8, x8, #0x1
1000240ec:     	tbz	w12, #0x0, 0x100024094 <object::read::archive::parse_u64_digits+0x50>
1000240f0:     	b	0x100024150 <object::read::archive::parse_u64_digits+0x10c>
1000240f4:     	mov	x11, #0x0               ; =0
1000240f8:     	mov	x1, x11
1000240fc:     	cbz	x8, 0x100024144 <object::read::archive::parse_u64_digits+0x100>
100024100:     	ldrb	w9, [x0], #0x1
100024104:     	cmp	w9, #0x20
100024108:     	b.eq	0x100024144 <object::read::archive::parse_u64_digits+0x100>
10002410c:     	sub	w11, w9, #0x30
100024110:     	cmp	w11, w2
100024114:     	b.hs	0x10002414c <object::read::archive::parse_u64_digits+0x108>
100024118:     	mov	x9, #0x0                ; =0
10002411c:     	umulh	x12, x1, x10
100024120:     	cmp	xzr, x12
100024124:     	cset	w13, ne
100024128:     	mul	x12, x1, x10
10002412c:     	adds	x11, x12, w11, uxtw
100024130:     	cset	w12, hs
100024134:     	tbnz	w13, #0x0, 0x100024150 <object::read::archive::parse_u64_digits+0x10c>
100024138:     	sub	x8, x8, #0x1
10002413c:     	tbz	w12, #0x0, 0x1000240f8 <object::read::archive::parse_u64_digits+0xb4>
100024140:     	b	0x100024150 <object::read::archive::parse_u64_digits+0x10c>
100024144:     	mov	w9, #0x1                ; =1
100024148:     	b	0x100024150 <object::read::archive::parse_u64_digits+0x10c>
10002414c:     	mov	x9, #0x0                ; =0
100024150:     	mov	x0, x9
100024154:     	ldp	x29, x30, [sp], #0x10
100024158:     	ret
10002415c:     	ldrb	w8, [x0]
100024160:     	cmp	w8, #0x20
100024164:     	b.ne	0x100024174 <object::read::archive::parse_u64_digits+0x130>
100024168:     	mov	x1, #0x0                ; =0
10002416c:     	mov	w9, #0x1                ; =1
100024170:     	b	0x100024150 <object::read::archive::parse_u64_digits+0x10c>
100024174:     	adrp	x0, 0x100039000 <dyld_stub_binder+0x100039000>
100024178:     	add	x0, x0, #0x90d
10002417c:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024180:     	add	x2, x2, #0xa0
100024184:     	mov	w1, #0x8f               ; =143
100024188:     	bl	0x100035130 <core::panicking::panic_fmt>

000000010002418c <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
10002418c:     	stp	x29, x30, [sp, #-0x10]!
100024190:     	mov	x29, sp
100024194:     	mov	x9, x0
100024198:     	cbz	x1, 0x1000241a8 <object::read::archive::parse_sysv_extended_name+0x1c>
10002419c:     	ldrb	w8, [x9]
1000241a0:     	cmp	w8, #0x20
1000241a4:     	b.eq	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
1000241a8:     	mov	x10, #0x0               ; =0
1000241ac:     	mov	w11, #0xa               ; =10
1000241b0:     	cbz	x1, 0x1000241fc <object::read::archive::parse_sysv_extended_name+0x70>
1000241b4:     	ldrb	w8, [x9], #0x1
1000241b8:     	cmp	w8, #0x20
1000241bc:     	b.eq	0x1000241fc <object::read::archive::parse_sysv_extended_name+0x70>
1000241c0:     	sub	w8, w8, #0x30
1000241c4:     	cmp	w8, #0x9
1000241c8:     	b.hi	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
1000241cc:     	mov	x0, #0x0                ; =0
1000241d0:     	umulh	x12, x10, x11
1000241d4:     	cmp	xzr, x12
1000241d8:     	cset	w13, ne
1000241dc:     	add	x10, x10, x10, lsl #2
1000241e0:     	lsl	x10, x10, #1
1000241e4:     	adds	x10, x10, w8, uxtw
1000241e8:     	cset	w12, hs
1000241ec:     	tbnz	w13, #0x0, 0x1000243ac <object::read::archive::parse_sysv_extended_name+0x220>
1000241f0:     	sub	x1, x1, #0x1
1000241f4:     	tbz	w12, #0x0, 0x1000241b0 <object::read::archive::parse_sysv_extended_name+0x24>
1000241f8:     	b	0x1000243ac <object::read::archive::parse_sysv_extended_name+0x220>
1000241fc:     	subs	x1, x3, x10
100024200:     	b.lo	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024204:     	b.ls	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024208:     	add	x9, x2, x10
10002420c:     	cmp	x1, #0xf
100024210:     	b.hi	0x100024240 <object::read::archive::parse_sysv_extended_name+0xb4>
100024214:     	mov	x11, x1
100024218:     	mov	x10, x9
10002421c:     	ldrb	w8, [x10]
100024220:     	cmp	w8, #0x0
100024224:     	ccmp	w8, #0xa, #0x4, ne
100024228:     	b.eq	0x100024270 <object::read::archive::parse_sysv_extended_name+0xe4>
10002422c:     	mov	x0, #0x0                ; =0
100024230:     	add	x10, x10, #0x1
100024234:     	subs	x11, x11, #0x1
100024238:     	b.ne	0x10002421c <object::read::archive::parse_sysv_extended_name+0x90>
10002423c:     	b	0x1000243ac <object::read::archive::parse_sysv_extended_name+0x220>
100024240:     	ldr	q0, [x9]
100024244:     	movi.16b	v1, #0xa
100024248:     	cmeq.16b	v1, v0, v1
10002424c:     	cmeq.16b	v0, v0, #0
100024250:     	orr.16b	v0, v1, v0
100024254:     	shrn.8b	v0, v0, #0x4
100024258:     	fmov	x8, d0
10002425c:     	ands	x8, x8, #0x8888888888888888
100024260:     	b.eq	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x11c>
100024264:     	rbit	x8, x8
100024268:     	clz	x8, x8
10002426c:     	add	x10, x9, x8, lsr #2
100024270:     	sub	x8, x10, x9
100024274:     	cmp	x8, x1
100024278:     	b.hs	0x100024408 <object::read::archive::parse_sysv_extended_name+0x27c>
10002427c:     	ldrb	w10, [x9, x8]
100024280:     	cmp	w10, #0xa
100024284:     	b.ne	0x1000242a0 <object::read::archive::parse_sysv_extended_name+0x114>
100024288:     	cbz	x8, 0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
10002428c:     	sub	x8, x8, #0x1
100024290:     	ldrb	w10, [x9, x8]
100024294:     	cmp	w10, #0x2f
100024298:     	csel	x0, x9, xzr, eq
10002429c:     	b	0x1000243ac <object::read::archive::parse_sysv_extended_name+0x220>
1000242a0:     	mov	x0, x9
1000242a4:     	b	0x1000243ac <object::read::archive::parse_sysv_extended_name+0x220>
1000242a8:     	add	x8, x2, x3
1000242ac:     	and	x12, x9, #0xf
1000242b0:     	mov	w11, #0x10              ; =16
1000242b4:     	sub	x13, x11, x12
1000242b8:     	add	x11, x9, x13
1000242bc:     	cmp	x1, #0x20
1000242c0:     	b.lo	0x100024330 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000242c4:     	sub	x14, x3, #0x20
1000242c8:     	add	x13, x13, x10
1000242cc:     	cmp	x13, x14
1000242d0:     	b.gt	0x100024330 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000242d4:     	sub	x11, x8, #0x20
1000242d8:     	sub	x10, x10, x12
1000242dc:     	add	x10, x2, x10
1000242e0:     	add	x10, x10, #0x20
1000242e4:     	movi.16b	v0, #0xa
1000242e8:     	mov	x12, x10
1000242ec:     	ldr	q1, [x12, #-0x10]!
1000242f0:     	ldr	q2, [x10]
1000242f4:     	cmeq.16b	v3, v1, v0
1000242f8:     	cmeq.16b	v4, v2, v0
1000242fc:     	cmeq.16b	v1, v1, #0
100024300:     	cmeq.16b	v5, v2, #0
100024304:     	orr.16b	v2, v1, v3
100024308:     	orr.16b	v1, v5, v4
10002430c:     	orr.16b	v3, v1, v2
100024310:     	umaxp.16b	v3, v3, v3
100024314:     	fmov	x13, d3
100024318:     	cbnz	x13, 0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x22c>
10002431c:     	add	x10, x10, #0x20
100024320:     	add	x12, x12, #0x20
100024324:     	cmp	x12, x11
100024328:     	b.ls	0x1000242e8 <object::read::archive::parse_sysv_extended_name+0x15c>
10002432c:     	sub	x11, x10, #0x10
100024330:     	sub	x10, x8, #0x10
100024334:     	cmp	x11, x10
100024338:     	b.hi	0x10002436c <object::read::archive::parse_sysv_extended_name+0x1e0>
10002433c:     	movi.16b	v0, #0xa
100024340:     	ldr	q1, [x11]
100024344:     	cmeq.16b	v2, v1, v0
100024348:     	cmeq.16b	v1, v1, #0
10002434c:     	orr.16b	v1, v1, v2
100024350:     	shrn.8b	v1, v1, #0x4
100024354:     	fmov	x12, d1
100024358:     	ands	x12, x12, #0x8888888888888888
10002435c:     	b.ne	0x1000243dc <object::read::archive::parse_sysv_extended_name+0x250>
100024360:     	add	x11, x11, #0x10
100024364:     	cmp	x11, x10
100024368:     	b.ls	0x100024340 <object::read::archive::parse_sysv_extended_name+0x1b4>
10002436c:     	cmp	x11, x8
100024370:     	b.hs	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024374:     	ldr	q0, [x8, #-0x10]!
100024378:     	movi.16b	v1, #0xa
10002437c:     	cmeq.16b	v1, v0, v1
100024380:     	cmeq.16b	v0, v0, #0
100024384:     	orr.16b	v0, v0, v1
100024388:     	shrn.8b	v0, v0, #0x4
10002438c:     	fmov	x10, d0
100024390:     	ands	x10, x10, #0x8888888888888888
100024394:     	b.eq	0x1000243a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024398:     	rbit	x10, x10
10002439c:     	clz	x10, x10
1000243a0:     	add	x10, x8, x10, lsr #2
1000243a4:     	b	0x100024270 <object::read::archive::parse_sysv_extended_name+0xe4>
1000243a8:     	mov	x0, #0x0                ; =0
1000243ac:     	mov	x1, x8
1000243b0:     	ldp	x29, x30, [sp], #0x10
1000243b4:     	ret
1000243b8:     	shrn.8b	v0, v2, #0x4
1000243bc:     	fmov	x8, d0
1000243c0:     	ands	x8, x8, #0x8888888888888888
1000243c4:     	b.eq	0x1000243ec <object::read::archive::parse_sysv_extended_name+0x260>
1000243c8:     	rbit	x8, x8
1000243cc:     	clz	x8, x8
1000243d0:     	add	x8, x10, x8, lsr #2
1000243d4:     	sub	x10, x8, #0x10
1000243d8:     	b	0x100024270 <object::read::archive::parse_sysv_extended_name+0xe4>
1000243dc:     	rbit	x8, x12
1000243e0:     	clz	x8, x8
1000243e4:     	add	x10, x11, x8, lsr #2
1000243e8:     	b	0x100024270 <object::read::archive::parse_sysv_extended_name+0xe4>
1000243ec:     	shrn.8b	v0, v1, #0x4
1000243f0:     	fmov	x8, d0
1000243f4:     	and	x8, x8, #0x8888888888888888
1000243f8:     	rbit	x8, x8
1000243fc:     	clz	x8, x8
100024400:     	add	x10, x10, x8, lsr #2
100024404:     	b	0x100024270 <object::read::archive::parse_sysv_extended_name+0xe4>
100024408:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
10002440c:     	add	x2, x2, #0xb8
100024410:     	mov	x0, x8
100024414:     	bl	0x100034fc0 <core::panicking::panic_bounds_check>
