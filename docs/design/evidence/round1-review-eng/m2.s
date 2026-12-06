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
100000990:     	bl	0x100034fcc <core::panicking::panic_bounds_check>
100000994:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000998:     	add	x2, x2, #0x58
10000099c:     	mov	x0, x8
1000009a0:     	bl	0x100034fcc <core::panicking::panic_bounds_check>

00000001000009a4 <m::mac2>:
; m::mac2():
; review-eng/m.rs:4
1000009a4:     	cmp	w0, #0x0
1000009a8:     	b.le	0x1000009c8 <m::mac2+0x24>
1000009ac:     	mov	x8, x0
1000009b0:     	mov	w0, #0x3                ; =3
; review-eng/m.rs:4
1000009b4:     	cmp	w8, #0xa
1000009b8:     	b.lo	0x1000009c4 <m::mac2+0x20>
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
1000009f0:     	bl	0x100000c74 <__rustc::__rust_no_alloc_shim_is_unstable_v2>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:101
1000009f4:     	mov	w0, #0x10               ; =16
1000009f8:     	mov	w1, #0x4                ; =4
1000009fc:     	bl	0x100000c64 <__rustc::__rust_alloc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:248
100000a00:     	cbz	x0, 0x100000b94 <m::main+0x1b4>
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
100000b0c:     	bl	0x100000bc4 <m::alpha>
100000b10:     	str	w0, [sp, #0x3c]
100000b14:     	add	x8, sp, #0x20
; review-eng/m.rs:12
100000b18:     	adrp	x9, 0x100030000 <<core::bstr::ByteStr as core::fmt::Display>::fmt+0x450>
100000b1c:     	add	x9, x9, #0x2b8
100000b20:     	stp	x8, x9, [sp, #0x40]
100000b24:     	add	x8, sp, #0x24
100000b28:     	stp	x8, x9, [sp, #0x50]
100000b2c:     	add	x8, sp, #0x28
100000b30:     	adrp	x10, 0x100030000 <<core::bstr::ByteStr as core::fmt::Display>::fmt+0x450>
100000b34:     	add	x10, x10, #0x66c
100000b38:     	stp	x8, x10, [sp, #0x60]
100000b3c:     	add	x8, sp, #0x30
100000b40:     	stp	x8, x9, [sp, #0x70]
100000b44:     	add	x8, sp, #0x34
100000b48:     	stp	x8, x9, [sp, #0x80]
100000b4c:     	add	x8, sp, #0x38
100000b50:     	stp	x8, x9, [sp, #0x90]
100000b54:     	add	x8, sp, #0x3c
100000b58:     	stp	x8, x9, [sp, #0xa0]
100000b5c:     	adrp	x0, 0x100036000 <GCC_except_table487+0x14>
100000b60:     	add	x0, x0, #0xa89
100000b64:     	add	x1, sp, #0x40
100000b68:     	bl	0x10001b444 <std::io::stdio::_print>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000b6c:     	ldr	x8, [sp, #0x8]
100000b70:     	cbz	x8, 0x100000b84 <m::main+0x1a4>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000b74:     	lsl	x1, x8, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:644
100000b78:     	ldr	x0, [sp, #0x10]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000b7c:     	mov	w2, #0x4                ; =4
100000b80:     	bl	0x100000c68 <__rustc::__rust_dealloc>
; review-eng/m.rs:13
100000b84:     	ldp	x29, x30, [sp, #0xc0]
100000b88:     	ldp	x20, x19, [sp, #0xb0]
100000b8c:     	add	sp, sp, #0xd0
100000b90:     	ret
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/boxed.rs:250
100000b94:     	mov	w0, #0x4                ; =4
100000b98:     	mov	w1, #0x10               ; =16
100000b9c:     	bl	0x100034e28 <alloc::alloc::handle_alloc_error>
100000ba0:     	mov	x19, x0
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:634
100000ba4:     	ldr	x8, [sp, #0x8]
100000ba8:     	cbz	x8, 0x100000bbc <m::main+0x1dc>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/num/uint_macros.rs:1359
100000bac:     	lsl	x1, x8, #2
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/raw_vec/mod.rs:644
100000bb0:     	ldr	x0, [sp, #0x10]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/alloc.rs:128
100000bb4:     	mov	w2, #0x4                ; =4
100000bb8:     	bl	0x100000c68 <__rustc::__rust_dealloc>
100000bbc:     	mov	x0, x19
100000bc0:     	bl	0x1000352dc <dyld_stub_binder+0x1000352dc>

0000000100000bc4 <m::alpha>:
; m::alpha():
; review-eng/m.rs:2
100000bc4:     	stp	x29, x30, [sp, #-0x10]!
100000bc8:     	mov	x29, sp
100000bcc:     	cbz	x1, 0x100000c04 <m::alpha+0x40>
100000bd0:     	ldr	w8, [x0]
100000bd4:     	cmp	w8, #0x0
100000bd8:     	b.le	0x100000bf8 <m::alpha+0x34>
100000bdc:     	cmp	x1, #0x1
100000be0:     	b.eq	0x100000c14 <m::alpha+0x50>
100000be4:     	ldr	w8, [x0, #0x4]
100000be8:     	cmp	w8, #0xa
100000bec:     	mov	w8, #0x7                ; =7
100000bf0:     	csinc	w0, w8, wzr, ge
100000bf4:     	b	0x100000bfc <m::alpha+0x38>
100000bf8:     	mov	w0, #0x7                ; =7
; review-eng/m.rs:2
100000bfc:     	ldp	x29, x30, [sp], #0x10
100000c00:     	ret
100000c04:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000c08:     	add	x2, x2, #0x70
100000c0c:     	mov	x0, #0x0                ; =0
100000c10:     	bl	0x100034fcc <core::panicking::panic_bounds_check>
100000c14:     	adrp	x2, 0x100044000 <dyld_stub_binder+0x100044000>
100000c18:     	add	x2, x2, #0x88
100000c1c:     	mov	w0, #0x1                ; =1
100000c20:     	bl	0x100034fcc <core::panicking::panic_bounds_check>

0000000100024050 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100024050:     	stp	x29, x30, [sp, #-0x10]!
100024054:     	mov	x29, sp
100024058:     	mov	x8, x1
10002405c:     	cbz	x1, 0x100024074 <object::read::archive::parse_u64_digits+0x24>
100024060:     	ldrb	w9, [x0]
100024064:     	cmp	w9, #0x20
100024068:     	b.ne	0x100024084 <object::read::archive::parse_u64_digits+0x34>
10002406c:     	mov	x9, #0x0                ; =0
100024070:     	b	0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024074:     	sub	w9, w2, #0x2
100024078:     	cmp	w9, #0x23
10002407c:     	b.lo	0x100024090 <object::read::archive::parse_u64_digits+0x40>
100024080:     	b	0x100024174 <object::read::archive::parse_u64_digits+0x124>
100024084:     	sub	w9, w2, #0x2
100024088:     	cmp	w9, #0x22
10002408c:     	b.hi	0x100024168 <object::read::archive::parse_u64_digits+0x118>
100024090:     	mov	w10, w2
100024094:     	cmp	w2, #0xa
100024098:     	b.ls	0x100024100 <object::read::archive::parse_u64_digits+0xb0>
10002409c:     	mov	x11, #0x0               ; =0
1000240a0:     	mov	x1, x11
1000240a4:     	cbz	x8, 0x100024150 <object::read::archive::parse_u64_digits+0x100>
1000240a8:     	ldrb	w9, [x0], #0x1
1000240ac:     	cmp	w9, #0x20
1000240b0:     	b.eq	0x100024150 <object::read::archive::parse_u64_digits+0x100>
1000240b4:     	sub	w11, w9, #0x41
1000240b8:     	and	w11, w11, #0xffffffdf
1000240bc:     	add	w11, w11, #0xa
1000240c0:     	sub	w12, w9, #0x30
1000240c4:     	cmp	w9, #0x39
1000240c8:     	csel	w11, w11, w12, hi
1000240cc:     	cmp	w11, w2
1000240d0:     	b.hs	0x100024158 <object::read::archive::parse_u64_digits+0x108>
1000240d4:     	mov	x9, #0x0                ; =0
1000240d8:     	umulh	x12, x1, x10
1000240dc:     	cmp	xzr, x12
1000240e0:     	cset	w13, ne
1000240e4:     	mul	x12, x1, x10
1000240e8:     	adds	x11, x12, w11, uxtw
1000240ec:     	cset	w12, hs
1000240f0:     	tbnz	w13, #0x0, 0x10002415c <object::read::archive::parse_u64_digits+0x10c>
1000240f4:     	sub	x8, x8, #0x1
1000240f8:     	tbz	w12, #0x0, 0x1000240a0 <object::read::archive::parse_u64_digits+0x50>
1000240fc:     	b	0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024100:     	mov	x11, #0x0               ; =0
100024104:     	mov	x1, x11
100024108:     	cbz	x8, 0x100024150 <object::read::archive::parse_u64_digits+0x100>
10002410c:     	ldrb	w9, [x0], #0x1
100024110:     	cmp	w9, #0x20
100024114:     	b.eq	0x100024150 <object::read::archive::parse_u64_digits+0x100>
100024118:     	sub	w11, w9, #0x30
10002411c:     	cmp	w11, w2
100024120:     	b.hs	0x100024158 <object::read::archive::parse_u64_digits+0x108>
100024124:     	mov	x9, #0x0                ; =0
100024128:     	umulh	x12, x1, x10
10002412c:     	cmp	xzr, x12
100024130:     	cset	w13, ne
100024134:     	mul	x12, x1, x10
100024138:     	adds	x11, x12, w11, uxtw
10002413c:     	cset	w12, hs
100024140:     	tbnz	w13, #0x0, 0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024144:     	sub	x8, x8, #0x1
100024148:     	tbz	w12, #0x0, 0x100024104 <object::read::archive::parse_u64_digits+0xb4>
10002414c:     	b	0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024150:     	mov	w9, #0x1                ; =1
100024154:     	b	0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024158:     	mov	x9, #0x0                ; =0
10002415c:     	mov	x0, x9
100024160:     	ldp	x29, x30, [sp], #0x10
100024164:     	ret
100024168:     	ldrb	w8, [x0]
10002416c:     	cmp	w8, #0x20
100024170:     	b.ne	0x100024180 <object::read::archive::parse_u64_digits+0x130>
100024174:     	mov	x1, #0x0                ; =0
100024178:     	mov	w9, #0x1                ; =1
10002417c:     	b	0x10002415c <object::read::archive::parse_u64_digits+0x10c>
100024180:     	adrp	x0, 0x100039000 <dyld_stub_binder+0x100039000>
100024184:     	add	x0, x0, #0x90d
100024188:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
10002418c:     	add	x2, x2, #0xa0
100024190:     	mov	w1, #0x8f               ; =143
100024194:     	bl	0x10003513c <core::panicking::panic_fmt>

0000000100024198 <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
100024198:     	stp	x29, x30, [sp, #-0x10]!
10002419c:     	mov	x29, sp
1000241a0:     	mov	x9, x0
1000241a4:     	cbz	x1, 0x1000241b4 <object::read::archive::parse_sysv_extended_name+0x1c>
1000241a8:     	ldrb	w8, [x9]
1000241ac:     	cmp	w8, #0x20
1000241b0:     	b.eq	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000241b4:     	mov	x10, #0x0               ; =0
1000241b8:     	mov	w11, #0xa               ; =10
1000241bc:     	cbz	x1, 0x100024208 <object::read::archive::parse_sysv_extended_name+0x70>
1000241c0:     	ldrb	w8, [x9], #0x1
1000241c4:     	cmp	w8, #0x20
1000241c8:     	b.eq	0x100024208 <object::read::archive::parse_sysv_extended_name+0x70>
1000241cc:     	sub	w8, w8, #0x30
1000241d0:     	cmp	w8, #0x9
1000241d4:     	b.hi	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000241d8:     	mov	x0, #0x0                ; =0
1000241dc:     	umulh	x12, x10, x11
1000241e0:     	cmp	xzr, x12
1000241e4:     	cset	w13, ne
1000241e8:     	add	x10, x10, x10, lsl #2
1000241ec:     	lsl	x10, x10, #1
1000241f0:     	adds	x10, x10, w8, uxtw
1000241f4:     	cset	w12, hs
1000241f8:     	tbnz	w13, #0x0, 0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x220>
1000241fc:     	sub	x1, x1, #0x1
100024200:     	tbz	w12, #0x0, 0x1000241bc <object::read::archive::parse_sysv_extended_name+0x24>
100024204:     	b	0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x220>
100024208:     	subs	x1, x3, x10
10002420c:     	b.lo	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024210:     	b.ls	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024214:     	add	x9, x2, x10
100024218:     	cmp	x1, #0xf
10002421c:     	b.hi	0x10002424c <object::read::archive::parse_sysv_extended_name+0xb4>
100024220:     	mov	x11, x1
100024224:     	mov	x10, x9
100024228:     	ldrb	w8, [x10]
10002422c:     	cmp	w8, #0x0
100024230:     	ccmp	w8, #0xa, #0x4, ne
100024234:     	b.eq	0x10002427c <object::read::archive::parse_sysv_extended_name+0xe4>
100024238:     	mov	x0, #0x0                ; =0
10002423c:     	add	x10, x10, #0x1
100024240:     	subs	x11, x11, #0x1
100024244:     	b.ne	0x100024228 <object::read::archive::parse_sysv_extended_name+0x90>
100024248:     	b	0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x220>
10002424c:     	ldr	q0, [x9]
100024250:     	movi.16b	v1, #0xa
100024254:     	cmeq.16b	v1, v0, v1
100024258:     	cmeq.16b	v0, v0, #0
10002425c:     	orr.16b	v0, v1, v0
100024260:     	shrn.8b	v0, v0, #0x4
100024264:     	fmov	x8, d0
100024268:     	ands	x8, x8, #0x8888888888888888
10002426c:     	b.eq	0x1000242b4 <object::read::archive::parse_sysv_extended_name+0x11c>
100024270:     	rbit	x8, x8
100024274:     	clz	x8, x8
100024278:     	add	x10, x9, x8, lsr #2
10002427c:     	sub	x8, x10, x9
100024280:     	cmp	x8, x1
100024284:     	b.hs	0x100024414 <object::read::archive::parse_sysv_extended_name+0x27c>
100024288:     	ldrb	w10, [x9, x8]
10002428c:     	cmp	w10, #0xa
100024290:     	b.ne	0x1000242ac <object::read::archive::parse_sysv_extended_name+0x114>
100024294:     	cbz	x8, 0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024298:     	sub	x8, x8, #0x1
10002429c:     	ldrb	w10, [x9, x8]
1000242a0:     	cmp	w10, #0x2f
1000242a4:     	csel	x0, x9, xzr, eq
1000242a8:     	b	0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x220>
1000242ac:     	mov	x0, x9
1000242b0:     	b	0x1000243b8 <object::read::archive::parse_sysv_extended_name+0x220>
1000242b4:     	add	x8, x2, x3
1000242b8:     	and	x12, x9, #0xf
1000242bc:     	mov	w11, #0x10              ; =16
1000242c0:     	sub	x13, x11, x12
1000242c4:     	add	x11, x9, x13
1000242c8:     	cmp	x1, #0x20
1000242cc:     	b.lo	0x10002433c <object::read::archive::parse_sysv_extended_name+0x1a4>
1000242d0:     	sub	x14, x3, #0x20
1000242d4:     	add	x13, x13, x10
1000242d8:     	cmp	x13, x14
1000242dc:     	b.gt	0x10002433c <object::read::archive::parse_sysv_extended_name+0x1a4>
1000242e0:     	sub	x11, x8, #0x20
1000242e4:     	sub	x10, x10, x12
1000242e8:     	add	x10, x2, x10
1000242ec:     	add	x10, x10, #0x20
1000242f0:     	movi.16b	v0, #0xa
1000242f4:     	mov	x12, x10
1000242f8:     	ldr	q1, [x12, #-0x10]!
1000242fc:     	ldr	q2, [x10]
100024300:     	cmeq.16b	v3, v1, v0
100024304:     	cmeq.16b	v4, v2, v0
100024308:     	cmeq.16b	v1, v1, #0
10002430c:     	cmeq.16b	v5, v2, #0
100024310:     	orr.16b	v2, v1, v3
100024314:     	orr.16b	v1, v5, v4
100024318:     	orr.16b	v3, v1, v2
10002431c:     	umaxp.16b	v3, v3, v3
100024320:     	fmov	x13, d3
100024324:     	cbnz	x13, 0x1000243c4 <object::read::archive::parse_sysv_extended_name+0x22c>
100024328:     	add	x10, x10, #0x20
10002432c:     	add	x12, x12, #0x20
100024330:     	cmp	x12, x11
100024334:     	b.ls	0x1000242f4 <object::read::archive::parse_sysv_extended_name+0x15c>
100024338:     	sub	x11, x10, #0x10
10002433c:     	sub	x10, x8, #0x10
100024340:     	cmp	x11, x10
100024344:     	b.hi	0x100024378 <object::read::archive::parse_sysv_extended_name+0x1e0>
100024348:     	movi.16b	v0, #0xa
10002434c:     	ldr	q1, [x11]
100024350:     	cmeq.16b	v2, v1, v0
100024354:     	cmeq.16b	v1, v1, #0
100024358:     	orr.16b	v1, v1, v2
10002435c:     	shrn.8b	v1, v1, #0x4
100024360:     	fmov	x12, d1
100024364:     	ands	x12, x12, #0x8888888888888888
100024368:     	b.ne	0x1000243e8 <object::read::archive::parse_sysv_extended_name+0x250>
10002436c:     	add	x11, x11, #0x10
100024370:     	cmp	x11, x10
100024374:     	b.ls	0x10002434c <object::read::archive::parse_sysv_extended_name+0x1b4>
100024378:     	cmp	x11, x8
10002437c:     	b.hs	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024380:     	ldr	q0, [x8, #-0x10]!
100024384:     	movi.16b	v1, #0xa
100024388:     	cmeq.16b	v1, v0, v1
10002438c:     	cmeq.16b	v0, v0, #0
100024390:     	orr.16b	v0, v0, v1
100024394:     	shrn.8b	v0, v0, #0x4
100024398:     	fmov	x10, d0
10002439c:     	ands	x10, x10, #0x8888888888888888
1000243a0:     	b.eq	0x1000243b4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000243a4:     	rbit	x10, x10
1000243a8:     	clz	x10, x10
1000243ac:     	add	x10, x8, x10, lsr #2
1000243b0:     	b	0x10002427c <object::read::archive::parse_sysv_extended_name+0xe4>
1000243b4:     	mov	x0, #0x0                ; =0
1000243b8:     	mov	x1, x8
1000243bc:     	ldp	x29, x30, [sp], #0x10
1000243c0:     	ret
1000243c4:     	shrn.8b	v0, v2, #0x4
1000243c8:     	fmov	x8, d0
1000243cc:     	ands	x8, x8, #0x8888888888888888
1000243d0:     	b.eq	0x1000243f8 <object::read::archive::parse_sysv_extended_name+0x260>
1000243d4:     	rbit	x8, x8
1000243d8:     	clz	x8, x8
1000243dc:     	add	x8, x10, x8, lsr #2
1000243e0:     	sub	x10, x8, #0x10
1000243e4:     	b	0x10002427c <object::read::archive::parse_sysv_extended_name+0xe4>
1000243e8:     	rbit	x8, x12
1000243ec:     	clz	x8, x8
1000243f0:     	add	x10, x11, x8, lsr #2
1000243f4:     	b	0x10002427c <object::read::archive::parse_sysv_extended_name+0xe4>
1000243f8:     	shrn.8b	v0, v1, #0x4
1000243fc:     	fmov	x8, d0
100024400:     	and	x8, x8, #0x8888888888888888
100024404:     	rbit	x8, x8
100024408:     	clz	x8, x8
10002440c:     	add	x10, x10, x8, lsr #2
100024410:     	b	0x10002427c <object::read::archive::parse_sysv_extended_name+0xe4>
100024414:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024418:     	add	x2, x2, #0xb8
10002441c:     	mov	x0, x8
100024420:     	bl	0x100034fcc <core::panicking::panic_bounds_check>
