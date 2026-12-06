00000001000008d4 <d::p>:
; d::p():
; review-eng/d.rs:5
1000008d4:     	sub	sp, sp, #0x10
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
1000008d8:     	str	w0, [sp, #0xc]
1000008dc:     	add	x8, sp, #0xc
1000008e0:     	ldr	w8, [sp, #0xc]
; review-eng/d.rs:5
1000008e4:     	cmp	w8, #0x5
1000008e8:     	cset	w0, gt
1000008ec:     	add	sp, sp, #0x10
1000008f0:     	ret

00000001000008f4 <d::wh>:
; d::wh():
; review-eng/d.rs:7
1000008f4:     	ldr	w8, [x0]
1000008f8:     	cbz	w8, 0x100000910 <d::wh+0x1c>
1000008fc:     	ldr	w8, [x0, #0x4]
100000900:     	cmp	w8, #0x0
100000904:     	mov	w8, #0x1                ; =1
100000908:     	cinc	x0, x8, ne
10000090c:     	ret
100000910:     	mov	x0, #0x0                ; =0
; review-eng/d.rs:7
100000914:     	ret

0000000100000918 <d::big>:
; d::big():
; review-eng/d.rs:9
100000918:     	mov	w8, #0x3e8              ; =1000
10000091c:     	cmp	x8, x0
100000920:     	ngcs	xzr, x1
100000924:     	cset	w0, lo
100000928:     	ret

000000010000092c <d::mac>:
; d::mac():
; review-eng/d.rs:12
10000092c:     	cmp	w0, #0x0
100000930:     	ccmp	w1, #0x0, #0x4, gt
100000934:     	cset	w0, gt
100000938:     	ret

000000010000093c <d::ovf>:
; d::ovf():
; review-eng/d.rs:10
10000093c:     	add	w8, w0, #0x1
100000940:     	cmp	w8, w1
100000944:     	ccmp	w1, #0x0, #0x4, gt
100000948:     	cset	w0, gt
10000094c:     	ret

0000000100000950 <d::val>:
; d::val():
; review-eng/d.rs:1
100000950:     	cmp	w0, #0x0
100000954:     	ccmp	w1, #0xa, #0x0, gt
100000958:     	cset	w0, lt
10000095c:     	ret

0000000100000960 <d::main>:
; d::main():
; review-eng/d.rs:13
100000960:     	sub	sp, sp, #0x100
100000964:     	stp	x22, x21, [sp, #0xd0]
100000968:     	stp	x20, x19, [sp, #0xe0]
10000096c:     	stp	x29, x30, [sp, #0xf0]
100000970:     	add	x29, sp, #0xf0
100000974:     	add	x21, sp, #0x30
100000978:     	mov	w8, #0x3                ; =3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
10000097c:     	str	w8, [sp, #0x30]
100000980:     	add	x8, sp, #0x30
100000984:     	ldrsw	x19, [sp, #0x30]
100000988:     	asr	x20, x19, #63
; review-eng/d.rs:15
10000098c:     	mov	x0, x19
100000990:     	mov	x1, x19
100000994:     	bl	0x100000950 <d::val>
100000998:     	strb	w0, [sp, #0x2]
10000099c:     	mov	x0, x19
1000009a0:     	mov	x1, x19
1000009a4:     	bl	0x100000b08 <d::ret_or>
1000009a8:     	strb	w0, [sp, #0x3]
1000009ac:     	mov	x0, x19
1000009b0:     	bl	0x100000aac <d::same>
1000009b4:     	str	w0, [sp, #0x4]
1000009b8:     	mov	x0, x19
1000009bc:     	mov	x1, x19
1000009c0:     	bl	0x100000abc <d::calls>
1000009c4:     	str	w0, [sp, #0x8]
1000009c8:     	mov	x0, x19
1000009cc:     	bl	0x100000afc <d::guard>
1000009d0:     	str	w0, [sp, #0xc]
1000009d4:     	stp	w19, wzr, [sp, #0x18]
1000009d8:     	add	x0, sp, #0x18
1000009dc:     	bl	0x1000008f4 <d::wh>
1000009e0:     	str	x0, [sp, #0x10]
1000009e4:     	mov	w8, #0x1                ; =1
; review-eng/d.rs:15
1000009e8:     	str	w8, [sp, #0x20]
1000009ec:     	mov	x0, x19
1000009f0:     	mov	x1, x20
1000009f4:     	bl	0x100000918 <d::big>
1000009f8:     	str	w0, [sp, #0x24]
1000009fc:     	mov	x0, x19
100000a00:     	mov	x1, x19
100000a04:     	bl	0x10000093c <d::ovf>
100000a08:     	str	w0, [sp, #0x28]
100000a0c:     	mov	x0, x19
100000a10:     	mov	x1, x19
100000a14:     	bl	0x10000092c <d::mac>
100000a18:     	str	w0, [sp, #0x2c]
100000a1c:     	add	x8, sp, #0x2
; review-eng/d.rs:15
100000a20:     	adrp	x9, 0x100030000 <<core::fmt::Arguments as core::fmt::Display>::fmt+0x4>
100000a24:     	add	x9, x9, #0x634
100000a28:     	stp	x8, x9, [sp, #0x30]
100000a2c:     	add	x8, sp, #0x3
100000a30:     	stp	x8, x9, [sp, #0x40]
100000a34:     	add	x8, sp, #0x4
100000a38:     	adrp	x9, 0x100030000 <<core::fmt::Arguments as core::fmt::Display>::fmt+0x4>
100000a3c:     	add	x9, x9, #0x1ac
100000a40:     	stp	x8, x9, [sp, #0x50]
100000a44:     	add	x8, sp, #0x8
100000a48:     	stp	x8, x9, [sp, #0x60]
100000a4c:     	add	x8, sp, #0xc
100000a50:     	stp	x8, x9, [sp, #0x70]
100000a54:     	add	x8, sp, #0x10
100000a58:     	str	x8, [sp, #0x80]
100000a5c:     	adrp	x8, 0x100030000 <<core::fmt::Arguments as core::fmt::Display>::fmt+0x4>
100000a60:     	add	x8, x8, #0x560
100000a64:     	add	x10, sp, #0x20
100000a68:     	stp	x8, x10, [x21, #0x58]
100000a6c:     	add	x8, sp, #0x24
100000a70:     	stp	x9, x8, [x21, #0x68]
100000a74:     	add	x8, sp, #0x28
100000a78:     	stp	x9, x8, [x21, #0x78]
100000a7c:     	add	x8, sp, #0x2c
100000a80:     	stp	x9, x8, [x21, #0x88]
100000a84:     	str	x9, [x21, #0x98]
100000a88:     	adrp	x0, 0x100035000 <core::panicking::assert_failed_inner+0xa4>
100000a8c:     	add	x0, x0, #0x810
100000a90:     	add	x1, sp, #0x30
100000a94:     	bl	0x10001b338 <std::io::stdio::_print>
; review-eng/d.rs:16
100000a98:     	ldp	x29, x30, [sp, #0xf0]
100000a9c:     	ldp	x20, x19, [sp, #0xe0]
100000aa0:     	ldp	x22, x21, [sp, #0xd0]
100000aa4:     	add	sp, sp, #0x100
100000aa8:     	ret

0000000100000aac <d::same>:
; d::same():
; review-eng/d.rs:3
100000aac:     	cmp	w0, #0x1
100000ab0:     	mov	w8, #0x1                ; =1
100000ab4:     	cinc	w0, w8, lt
100000ab8:     	ret

0000000100000abc <d::calls>:
; d::calls():
; review-eng/d.rs:4
100000abc:     	stp	x20, x19, [sp, #-0x20]!
100000ac0:     	stp	x29, x30, [sp, #0x10]
100000ac4:     	add	x29, sp, #0x10
100000ac8:     	mov	x20, x1
100000acc:     	bl	0x1000008d4 <d::p>
100000ad0:     	mov	w19, #0x16              ; =22
; review-eng/d.rs:4
100000ad4:     	cbz	w0, 0x100000aec <d::calls+0x30>
100000ad8:     	mov	x0, x20
100000adc:     	bl	0x1000008d4 <d::p>
100000ae0:     	mov	w8, #0xb                ; =11
100000ae4:     	cmp	w0, #0x0
100000ae8:     	csel	w19, w8, w19, ne
100000aec:     	mov	x0, x19
100000af0:     	ldp	x29, x30, [sp, #0x10]
100000af4:     	ldp	x20, x19, [sp], #0x20
100000af8:     	ret

0000000100000afc <d::guard>:
; d::guard():
; review-eng/d.rs:6
100000afc:     	cmp	w0, #0x2
100000b00:     	cset	w0, gt
100000b04:     	ret

0000000100000b08 <d::ret_or>:
; d::ret_or():
; review-eng/d.rs:2
100000b08:     	cmp	w0, #0x3
100000b0c:     	ccmp	w1, #0x7, #0x4, ne
100000b10:     	cset	w0, eq
100000b14:     	ret

0000000100023f44 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100023f44:     	stp	x29, x30, [sp, #-0x10]!
100023f48:     	mov	x29, sp
100023f4c:     	mov	x8, x1
100023f50:     	cbz	x1, 0x100023f68 <object::read::archive::parse_u64_digits+0x24>
100023f54:     	ldrb	w9, [x0]
100023f58:     	cmp	w9, #0x20
100023f5c:     	b.ne	0x100023f78 <object::read::archive::parse_u64_digits+0x34>
100023f60:     	mov	x9, #0x0                ; =0
100023f64:     	b	0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100023f68:     	sub	w9, w2, #0x2
100023f6c:     	cmp	w9, #0x23
100023f70:     	b.lo	0x100023f84 <object::read::archive::parse_u64_digits+0x40>
100023f74:     	b	0x100024068 <object::read::archive::parse_u64_digits+0x124>
100023f78:     	sub	w9, w2, #0x2
100023f7c:     	cmp	w9, #0x22
100023f80:     	b.hi	0x10002405c <object::read::archive::parse_u64_digits+0x118>
100023f84:     	mov	w10, w2
100023f88:     	cmp	w2, #0xa
100023f8c:     	b.ls	0x100023ff4 <object::read::archive::parse_u64_digits+0xb0>
100023f90:     	mov	x11, #0x0               ; =0
100023f94:     	mov	x1, x11
100023f98:     	cbz	x8, 0x100024044 <object::read::archive::parse_u64_digits+0x100>
100023f9c:     	ldrb	w9, [x0], #0x1
100023fa0:     	cmp	w9, #0x20
100023fa4:     	b.eq	0x100024044 <object::read::archive::parse_u64_digits+0x100>
100023fa8:     	sub	w11, w9, #0x41
100023fac:     	and	w11, w11, #0xffffffdf
100023fb0:     	add	w11, w11, #0xa
100023fb4:     	sub	w12, w9, #0x30
100023fb8:     	cmp	w9, #0x39
100023fbc:     	csel	w11, w11, w12, hi
100023fc0:     	cmp	w11, w2
100023fc4:     	b.hs	0x10002404c <object::read::archive::parse_u64_digits+0x108>
100023fc8:     	mov	x9, #0x0                ; =0
100023fcc:     	umulh	x12, x1, x10
100023fd0:     	cmp	xzr, x12
100023fd4:     	cset	w13, ne
100023fd8:     	mul	x12, x1, x10
100023fdc:     	adds	x11, x12, w11, uxtw
100023fe0:     	cset	w12, hs
100023fe4:     	tbnz	w13, #0x0, 0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100023fe8:     	sub	x8, x8, #0x1
100023fec:     	tbz	w12, #0x0, 0x100023f94 <object::read::archive::parse_u64_digits+0x50>
100023ff0:     	b	0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100023ff4:     	mov	x11, #0x0               ; =0
100023ff8:     	mov	x1, x11
100023ffc:     	cbz	x8, 0x100024044 <object::read::archive::parse_u64_digits+0x100>
100024000:     	ldrb	w9, [x0], #0x1
100024004:     	cmp	w9, #0x20
100024008:     	b.eq	0x100024044 <object::read::archive::parse_u64_digits+0x100>
10002400c:     	sub	w11, w9, #0x30
100024010:     	cmp	w11, w2
100024014:     	b.hs	0x10002404c <object::read::archive::parse_u64_digits+0x108>
100024018:     	mov	x9, #0x0                ; =0
10002401c:     	umulh	x12, x1, x10
100024020:     	cmp	xzr, x12
100024024:     	cset	w13, ne
100024028:     	mul	x12, x1, x10
10002402c:     	adds	x11, x12, w11, uxtw
100024030:     	cset	w12, hs
100024034:     	tbnz	w13, #0x0, 0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100024038:     	sub	x8, x8, #0x1
10002403c:     	tbz	w12, #0x0, 0x100023ff8 <object::read::archive::parse_u64_digits+0xb4>
100024040:     	b	0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100024044:     	mov	w9, #0x1                ; =1
100024048:     	b	0x100024050 <object::read::archive::parse_u64_digits+0x10c>
10002404c:     	mov	x9, #0x0                ; =0
100024050:     	mov	x0, x9
100024054:     	ldp	x29, x30, [sp], #0x10
100024058:     	ret
10002405c:     	ldrb	w8, [x0]
100024060:     	cmp	w8, #0x20
100024064:     	b.ne	0x100024074 <object::read::archive::parse_u64_digits+0x130>
100024068:     	mov	x1, #0x0                ; =0
10002406c:     	mov	w9, #0x1                ; =1
100024070:     	b	0x100024050 <object::read::archive::parse_u64_digits+0x10c>
100024074:     	adrp	x0, 0x100039000 <dyld_stub_binder+0x100039000>
100024078:     	add	x0, x0, #0x81d
10002407c:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024080:     	add	x2, x2, #0x40
100024084:     	mov	w1, #0x8f               ; =143
100024088:     	bl	0x100035064 <core::panicking::panic_fmt>

000000010002408c <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
10002408c:     	stp	x29, x30, [sp, #-0x10]!
100024090:     	mov	x29, sp
100024094:     	mov	x9, x0
100024098:     	cbz	x1, 0x1000240a8 <object::read::archive::parse_sysv_extended_name+0x1c>
10002409c:     	ldrb	w8, [x9]
1000240a0:     	cmp	w8, #0x20
1000240a4:     	b.eq	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240a8:     	mov	x10, #0x0               ; =0
1000240ac:     	mov	w11, #0xa               ; =10
1000240b0:     	cbz	x1, 0x1000240fc <object::read::archive::parse_sysv_extended_name+0x70>
1000240b4:     	ldrb	w8, [x9], #0x1
1000240b8:     	cmp	w8, #0x20
1000240bc:     	b.eq	0x1000240fc <object::read::archive::parse_sysv_extended_name+0x70>
1000240c0:     	sub	w8, w8, #0x30
1000240c4:     	cmp	w8, #0x9
1000240c8:     	b.hi	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240cc:     	mov	x0, #0x0                ; =0
1000240d0:     	umulh	x12, x10, x11
1000240d4:     	cmp	xzr, x12
1000240d8:     	cset	w13, ne
1000240dc:     	add	x10, x10, x10, lsl #2
1000240e0:     	lsl	x10, x10, #1
1000240e4:     	adds	x10, x10, w8, uxtw
1000240e8:     	cset	w12, hs
1000240ec:     	tbnz	w13, #0x0, 0x1000242ac <object::read::archive::parse_sysv_extended_name+0x220>
1000240f0:     	sub	x1, x1, #0x1
1000240f4:     	tbz	w12, #0x0, 0x1000240b0 <object::read::archive::parse_sysv_extended_name+0x24>
1000240f8:     	b	0x1000242ac <object::read::archive::parse_sysv_extended_name+0x220>
1000240fc:     	subs	x1, x3, x10
100024100:     	b.lo	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024104:     	b.ls	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024108:     	add	x9, x2, x10
10002410c:     	cmp	x1, #0xf
100024110:     	b.hi	0x100024140 <object::read::archive::parse_sysv_extended_name+0xb4>
100024114:     	mov	x11, x1
100024118:     	mov	x10, x9
10002411c:     	ldrb	w8, [x10]
100024120:     	cmp	w8, #0x0
100024124:     	ccmp	w8, #0xa, #0x4, ne
100024128:     	b.eq	0x100024170 <object::read::archive::parse_sysv_extended_name+0xe4>
10002412c:     	mov	x0, #0x0                ; =0
100024130:     	add	x10, x10, #0x1
100024134:     	subs	x11, x11, #0x1
100024138:     	b.ne	0x10002411c <object::read::archive::parse_sysv_extended_name+0x90>
10002413c:     	b	0x1000242ac <object::read::archive::parse_sysv_extended_name+0x220>
100024140:     	ldr	q0, [x9]
100024144:     	movi.16b	v1, #0xa
100024148:     	cmeq.16b	v1, v0, v1
10002414c:     	cmeq.16b	v0, v0, #0
100024150:     	orr.16b	v0, v1, v0
100024154:     	shrn.8b	v0, v0, #0x4
100024158:     	fmov	x8, d0
10002415c:     	ands	x8, x8, #0x8888888888888888
100024160:     	b.eq	0x1000241a8 <object::read::archive::parse_sysv_extended_name+0x11c>
100024164:     	rbit	x8, x8
100024168:     	clz	x8, x8
10002416c:     	add	x10, x9, x8, lsr #2
100024170:     	sub	x8, x10, x9
100024174:     	cmp	x8, x1
100024178:     	b.hs	0x100024308 <object::read::archive::parse_sysv_extended_name+0x27c>
10002417c:     	ldrb	w10, [x9, x8]
100024180:     	cmp	w10, #0xa
100024184:     	b.ne	0x1000241a0 <object::read::archive::parse_sysv_extended_name+0x114>
100024188:     	cbz	x8, 0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
10002418c:     	sub	x8, x8, #0x1
100024190:     	ldrb	w10, [x9, x8]
100024194:     	cmp	w10, #0x2f
100024198:     	csel	x0, x9, xzr, eq
10002419c:     	b	0x1000242ac <object::read::archive::parse_sysv_extended_name+0x220>
1000241a0:     	mov	x0, x9
1000241a4:     	b	0x1000242ac <object::read::archive::parse_sysv_extended_name+0x220>
1000241a8:     	add	x8, x2, x3
1000241ac:     	and	x12, x9, #0xf
1000241b0:     	mov	w11, #0x10              ; =16
1000241b4:     	sub	x13, x11, x12
1000241b8:     	add	x11, x9, x13
1000241bc:     	cmp	x1, #0x20
1000241c0:     	b.lo	0x100024230 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241c4:     	sub	x14, x3, #0x20
1000241c8:     	add	x13, x13, x10
1000241cc:     	cmp	x13, x14
1000241d0:     	b.gt	0x100024230 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241d4:     	sub	x11, x8, #0x20
1000241d8:     	sub	x10, x10, x12
1000241dc:     	add	x10, x2, x10
1000241e0:     	add	x10, x10, #0x20
1000241e4:     	movi.16b	v0, #0xa
1000241e8:     	mov	x12, x10
1000241ec:     	ldr	q1, [x12, #-0x10]!
1000241f0:     	ldr	q2, [x10]
1000241f4:     	cmeq.16b	v3, v1, v0
1000241f8:     	cmeq.16b	v4, v2, v0
1000241fc:     	cmeq.16b	v1, v1, #0
100024200:     	cmeq.16b	v5, v2, #0
100024204:     	orr.16b	v2, v1, v3
100024208:     	orr.16b	v1, v5, v4
10002420c:     	orr.16b	v3, v1, v2
100024210:     	umaxp.16b	v3, v3, v3
100024214:     	fmov	x13, d3
100024218:     	cbnz	x13, 0x1000242b8 <object::read::archive::parse_sysv_extended_name+0x22c>
10002421c:     	add	x10, x10, #0x20
100024220:     	add	x12, x12, #0x20
100024224:     	cmp	x12, x11
100024228:     	b.ls	0x1000241e8 <object::read::archive::parse_sysv_extended_name+0x15c>
10002422c:     	sub	x11, x10, #0x10
100024230:     	sub	x10, x8, #0x10
100024234:     	cmp	x11, x10
100024238:     	b.hi	0x10002426c <object::read::archive::parse_sysv_extended_name+0x1e0>
10002423c:     	movi.16b	v0, #0xa
100024240:     	ldr	q1, [x11]
100024244:     	cmeq.16b	v2, v1, v0
100024248:     	cmeq.16b	v1, v1, #0
10002424c:     	orr.16b	v1, v1, v2
100024250:     	shrn.8b	v1, v1, #0x4
100024254:     	fmov	x12, d1
100024258:     	ands	x12, x12, #0x8888888888888888
10002425c:     	b.ne	0x1000242dc <object::read::archive::parse_sysv_extended_name+0x250>
100024260:     	add	x11, x11, #0x10
100024264:     	cmp	x11, x10
100024268:     	b.ls	0x100024240 <object::read::archive::parse_sysv_extended_name+0x1b4>
10002426c:     	cmp	x11, x8
100024270:     	b.hs	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024274:     	ldr	q0, [x8, #-0x10]!
100024278:     	movi.16b	v1, #0xa
10002427c:     	cmeq.16b	v1, v0, v1
100024280:     	cmeq.16b	v0, v0, #0
100024284:     	orr.16b	v0, v0, v1
100024288:     	shrn.8b	v0, v0, #0x4
10002428c:     	fmov	x10, d0
100024290:     	ands	x10, x10, #0x8888888888888888
100024294:     	b.eq	0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x21c>
100024298:     	rbit	x10, x10
10002429c:     	clz	x10, x10
1000242a0:     	add	x10, x8, x10, lsr #2
1000242a4:     	b	0x100024170 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242a8:     	mov	x0, #0x0                ; =0
1000242ac:     	mov	x1, x8
1000242b0:     	ldp	x29, x30, [sp], #0x10
1000242b4:     	ret
1000242b8:     	shrn.8b	v0, v2, #0x4
1000242bc:     	fmov	x8, d0
1000242c0:     	ands	x8, x8, #0x8888888888888888
1000242c4:     	b.eq	0x1000242ec <object::read::archive::parse_sysv_extended_name+0x260>
1000242c8:     	rbit	x8, x8
1000242cc:     	clz	x8, x8
1000242d0:     	add	x8, x10, x8, lsr #2
1000242d4:     	sub	x10, x8, #0x10
1000242d8:     	b	0x100024170 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242dc:     	rbit	x8, x12
1000242e0:     	clz	x8, x8
1000242e4:     	add	x10, x11, x8, lsr #2
1000242e8:     	b	0x100024170 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242ec:     	shrn.8b	v0, v1, #0x4
1000242f0:     	fmov	x8, d0
1000242f4:     	and	x8, x8, #0x8888888888888888
1000242f8:     	rbit	x8, x8
1000242fc:     	clz	x8, x8
100024300:     	add	x10, x10, x8, lsr #2
100024304:     	b	0x100024170 <object::read::archive::parse_sysv_extended_name+0xe4>
100024308:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
10002430c:     	add	x2, x2, #0x58
100024310:     	mov	x0, x8
100024314:     	bl	0x100034ef4 <core::panicking::panic_bounds_check>
