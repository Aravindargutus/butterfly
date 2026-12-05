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
1000008f4:     	cmp	w1, #0x0
1000008f8:     	mov	w8, #0x1                ; =1
1000008fc:     	cinc	x8, x8, ne
100000900:     	cmp	w0, #0x0
100000904:     	csel	x0, xzr, x8, eq
100000908:     	ret

000000010000090c <d::big>:
; d::big():
; review-eng/d.rs:9
10000090c:     	mov	w8, #0x3e8              ; =1000
100000910:     	cmp	x8, x0
100000914:     	ngcs	xzr, x1
100000918:     	cset	w0, lo
10000091c:     	ret

0000000100000920 <d::mac>:
; d::mac():
; review-eng/d.rs:12
100000920:     	cmp	w0, #0x0
100000924:     	ccmp	w1, #0x0, #0x4, gt
100000928:     	cset	w0, gt
10000092c:     	ret

0000000100000930 <d::ovf>:
; d::ovf():
; review-eng/d.rs:10
100000930:     	add	w8, w0, #0x1
100000934:     	cmp	w8, w1
100000938:     	ccmp	w1, #0x0, #0x4, gt
10000093c:     	cset	w0, gt
100000940:     	ret

0000000100000944 <d::val>:
; d::val():
; review-eng/d.rs:1
100000944:     	cmp	w0, #0x0
100000948:     	ccmp	w1, #0xa, #0x0, gt
10000094c:     	cset	w0, lt
100000950:     	ret

0000000100000954 <d::main>:
; d::main():
; review-eng/d.rs:13
100000954:     	sub	sp, sp, #0x100
100000958:     	stp	x22, x21, [sp, #0xd0]
10000095c:     	stp	x20, x19, [sp, #0xe0]
100000960:     	stp	x29, x30, [sp, #0xf0]
100000964:     	add	x29, sp, #0xf0
100000968:     	add	x21, sp, #0x30
10000096c:     	mov	w8, #0x3                ; =3
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/hint.rs:491
100000970:     	str	w8, [sp, #0x30]
100000974:     	add	x8, sp, #0x30
100000978:     	ldrsw	x19, [sp, #0x30]
10000097c:     	asr	x20, x19, #63
; review-eng/d.rs:15
100000980:     	mov	x0, x19
100000984:     	mov	x1, x19
100000988:     	bl	0x100000944 <d::val>
10000098c:     	strb	w0, [sp, #0xa]
100000990:     	mov	x0, x19
100000994:     	mov	x1, x19
100000998:     	bl	0x100000af8 <d::ret_or>
10000099c:     	strb	w0, [sp, #0xb]
1000009a0:     	mov	x0, x19
1000009a4:     	bl	0x100000a9c <d::same>
1000009a8:     	str	w0, [sp, #0xc]
1000009ac:     	mov	x0, x19
1000009b0:     	mov	x1, x19
1000009b4:     	bl	0x100000aac <d::calls>
1000009b8:     	str	w0, [sp, #0x10]
1000009bc:     	mov	x0, x19
1000009c0:     	bl	0x100000aec <d::guard>
1000009c4:     	str	w0, [sp, #0x14]
1000009c8:     	mov	x0, x19
1000009cc:     	mov	w1, #0x0                ; =0
1000009d0:     	bl	0x1000008f4 <d::wh>
1000009d4:     	str	x0, [sp, #0x18]
1000009d8:     	mov	w8, #0x1                ; =1
; review-eng/d.rs:15
1000009dc:     	str	w8, [sp, #0x20]
1000009e0:     	mov	x0, x19
1000009e4:     	mov	x1, x20
1000009e8:     	bl	0x10000090c <d::big>
1000009ec:     	str	w0, [sp, #0x24]
1000009f0:     	mov	x0, x19
1000009f4:     	mov	x1, x19
1000009f8:     	bl	0x100000930 <d::ovf>
1000009fc:     	str	w0, [sp, #0x28]
100000a00:     	mov	x0, x19
100000a04:     	mov	x1, x19
100000a08:     	bl	0x100000920 <d::mac>
100000a0c:     	str	w0, [sp, #0x2c]
100000a10:     	add	x8, sp, #0xa
; review-eng/d.rs:15
100000a14:     	adrp	x9, 0x100030000 <<u64 as core::fmt::UpperHex>::fmt+0x4>
100000a18:     	add	x9, x9, #0x624
100000a1c:     	stp	x8, x9, [sp, #0x30]
100000a20:     	add	x8, sp, #0xb
100000a24:     	stp	x8, x9, [sp, #0x40]
100000a28:     	add	x8, sp, #0xc
100000a2c:     	adrp	x9, 0x100030000 <<u64 as core::fmt::UpperHex>::fmt+0x4>
100000a30:     	add	x9, x9, #0x19c
100000a34:     	stp	x8, x9, [sp, #0x50]
100000a38:     	add	x8, sp, #0x10
100000a3c:     	stp	x8, x9, [sp, #0x60]
100000a40:     	add	x8, sp, #0x14
100000a44:     	stp	x8, x9, [sp, #0x70]
100000a48:     	add	x8, sp, #0x18
100000a4c:     	adrp	x10, 0x100030000 <<u64 as core::fmt::UpperHex>::fmt+0x4>
100000a50:     	add	x10, x10, #0x550
100000a54:     	stp	x8, x10, [sp, #0x80]
100000a58:     	add	x8, sp, #0x20
100000a5c:     	stp	x8, x9, [x21, #0x60]
100000a60:     	add	x8, sp, #0x24
100000a64:     	stp	x8, x9, [x21, #0x70]
100000a68:     	add	x8, sp, #0x28
100000a6c:     	stp	x8, x9, [x21, #0x80]
100000a70:     	add	x8, sp, #0x2c
100000a74:     	stp	x8, x9, [x21, #0x90]
100000a78:     	adrp	x0, 0x100035000 <core::panicking::assert_failed_inner+0xb4>
100000a7c:     	add	x0, x0, #0x800
100000a80:     	add	x1, sp, #0x30
100000a84:     	bl	0x10001b328 <std::io::stdio::_print>
; review-eng/d.rs:16
100000a88:     	ldp	x29, x30, [sp, #0xf0]
100000a8c:     	ldp	x20, x19, [sp, #0xe0]
100000a90:     	ldp	x22, x21, [sp, #0xd0]
100000a94:     	add	sp, sp, #0x100
100000a98:     	ret

0000000100000a9c <d::same>:
; d::same():
; review-eng/d.rs:3
100000a9c:     	cmp	w0, #0x1
100000aa0:     	mov	w8, #0x1                ; =1
100000aa4:     	cinc	w0, w8, lt
100000aa8:     	ret

0000000100000aac <d::calls>:
; d::calls():
; review-eng/d.rs:4
100000aac:     	stp	x20, x19, [sp, #-0x20]!
100000ab0:     	stp	x29, x30, [sp, #0x10]
100000ab4:     	add	x29, sp, #0x10
100000ab8:     	mov	x20, x1
100000abc:     	bl	0x1000008d4 <d::p>
100000ac0:     	mov	w19, #0x16              ; =22
; review-eng/d.rs:4
100000ac4:     	cbz	w0, 0x100000adc <d::calls+0x30>
100000ac8:     	mov	x0, x20
100000acc:     	bl	0x1000008d4 <d::p>
100000ad0:     	mov	w8, #0xb                ; =11
100000ad4:     	cmp	w0, #0x0
100000ad8:     	csel	w19, w8, w19, ne
100000adc:     	mov	x0, x19
100000ae0:     	ldp	x29, x30, [sp, #0x10]
100000ae4:     	ldp	x20, x19, [sp], #0x20
100000ae8:     	ret

0000000100000aec <d::guard>:
; d::guard():
; review-eng/d.rs:6
100000aec:     	cmp	w0, #0x2
100000af0:     	cset	w0, gt
100000af4:     	ret

0000000100000af8 <d::ret_or>:
; d::ret_or():
; review-eng/d.rs:2
100000af8:     	cmp	w0, #0x3
100000afc:     	ccmp	w1, #0x7, #0x4, ne
100000b00:     	cset	w0, eq
100000b04:     	ret

0000000100023f34 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100023f34:     	stp	x29, x30, [sp, #-0x10]!
100023f38:     	mov	x29, sp
100023f3c:     	mov	x8, x1
100023f40:     	cbz	x1, 0x100023f58 <object::read::archive::parse_u64_digits+0x24>
100023f44:     	ldrb	w9, [x0]
100023f48:     	cmp	w9, #0x20
100023f4c:     	b.ne	0x100023f68 <object::read::archive::parse_u64_digits+0x34>
100023f50:     	mov	x9, #0x0                ; =0
100023f54:     	b	0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100023f58:     	sub	w9, w2, #0x2
100023f5c:     	cmp	w9, #0x23
100023f60:     	b.lo	0x100023f74 <object::read::archive::parse_u64_digits+0x40>
100023f64:     	b	0x100024058 <object::read::archive::parse_u64_digits+0x124>
100023f68:     	sub	w9, w2, #0x2
100023f6c:     	cmp	w9, #0x22
100023f70:     	b.hi	0x10002404c <object::read::archive::parse_u64_digits+0x118>
100023f74:     	mov	w10, w2
100023f78:     	cmp	w2, #0xa
100023f7c:     	b.ls	0x100023fe4 <object::read::archive::parse_u64_digits+0xb0>
100023f80:     	mov	x11, #0x0               ; =0
100023f84:     	mov	x1, x11
100023f88:     	cbz	x8, 0x100024034 <object::read::archive::parse_u64_digits+0x100>
100023f8c:     	ldrb	w9, [x0], #0x1
100023f90:     	cmp	w9, #0x20
100023f94:     	b.eq	0x100024034 <object::read::archive::parse_u64_digits+0x100>
100023f98:     	sub	w11, w9, #0x41
100023f9c:     	and	w11, w11, #0xffffffdf
100023fa0:     	add	w11, w11, #0xa
100023fa4:     	sub	w12, w9, #0x30
100023fa8:     	cmp	w9, #0x39
100023fac:     	csel	w11, w11, w12, hi
100023fb0:     	cmp	w11, w2
100023fb4:     	b.hs	0x10002403c <object::read::archive::parse_u64_digits+0x108>
100023fb8:     	mov	x9, #0x0                ; =0
100023fbc:     	umulh	x12, x1, x10
100023fc0:     	cmp	xzr, x12
100023fc4:     	cset	w13, ne
100023fc8:     	mul	x12, x1, x10
100023fcc:     	adds	x11, x12, w11, uxtw
100023fd0:     	cset	w12, hs
100023fd4:     	tbnz	w13, #0x0, 0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100023fd8:     	sub	x8, x8, #0x1
100023fdc:     	tbz	w12, #0x0, 0x100023f84 <object::read::archive::parse_u64_digits+0x50>
100023fe0:     	b	0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100023fe4:     	mov	x11, #0x0               ; =0
100023fe8:     	mov	x1, x11
100023fec:     	cbz	x8, 0x100024034 <object::read::archive::parse_u64_digits+0x100>
100023ff0:     	ldrb	w9, [x0], #0x1
100023ff4:     	cmp	w9, #0x20
100023ff8:     	b.eq	0x100024034 <object::read::archive::parse_u64_digits+0x100>
100023ffc:     	sub	w11, w9, #0x30
100024000:     	cmp	w11, w2
100024004:     	b.hs	0x10002403c <object::read::archive::parse_u64_digits+0x108>
100024008:     	mov	x9, #0x0                ; =0
10002400c:     	umulh	x12, x1, x10
100024010:     	cmp	xzr, x12
100024014:     	cset	w13, ne
100024018:     	mul	x12, x1, x10
10002401c:     	adds	x11, x12, w11, uxtw
100024020:     	cset	w12, hs
100024024:     	tbnz	w13, #0x0, 0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100024028:     	sub	x8, x8, #0x1
10002402c:     	tbz	w12, #0x0, 0x100023fe8 <object::read::archive::parse_u64_digits+0xb4>
100024030:     	b	0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100024034:     	mov	w9, #0x1                ; =1
100024038:     	b	0x100024040 <object::read::archive::parse_u64_digits+0x10c>
10002403c:     	mov	x9, #0x0                ; =0
100024040:     	mov	x0, x9
100024044:     	ldp	x29, x30, [sp], #0x10
100024048:     	ret
10002404c:     	ldrb	w8, [x0]
100024050:     	cmp	w8, #0x20
100024054:     	b.ne	0x100024064 <object::read::archive::parse_u64_digits+0x130>
100024058:     	mov	x1, #0x0                ; =0
10002405c:     	mov	w9, #0x1                ; =1
100024060:     	b	0x100024040 <object::read::archive::parse_u64_digits+0x10c>
100024064:     	adrp	x0, 0x100039000 <dyld_stub_binder+0x100039000>
100024068:     	add	x0, x0, #0x80d
10002406c:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024070:     	add	x2, x2, #0x40
100024074:     	mov	w1, #0x8f               ; =143
100024078:     	bl	0x100035054 <core::panicking::panic_fmt>

000000010002407c <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
10002407c:     	stp	x29, x30, [sp, #-0x10]!
100024080:     	mov	x29, sp
100024084:     	mov	x9, x0
100024088:     	cbz	x1, 0x100024098 <object::read::archive::parse_sysv_extended_name+0x1c>
10002408c:     	ldrb	w8, [x9]
100024090:     	cmp	w8, #0x20
100024094:     	b.eq	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
100024098:     	mov	x10, #0x0               ; =0
10002409c:     	mov	w11, #0xa               ; =10
1000240a0:     	cbz	x1, 0x1000240ec <object::read::archive::parse_sysv_extended_name+0x70>
1000240a4:     	ldrb	w8, [x9], #0x1
1000240a8:     	cmp	w8, #0x20
1000240ac:     	b.eq	0x1000240ec <object::read::archive::parse_sysv_extended_name+0x70>
1000240b0:     	sub	w8, w8, #0x30
1000240b4:     	cmp	w8, #0x9
1000240b8:     	b.hi	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240bc:     	mov	x0, #0x0                ; =0
1000240c0:     	umulh	x12, x10, x11
1000240c4:     	cmp	xzr, x12
1000240c8:     	cset	w13, ne
1000240cc:     	add	x10, x10, x10, lsl #2
1000240d0:     	lsl	x10, x10, #1
1000240d4:     	adds	x10, x10, w8, uxtw
1000240d8:     	cset	w12, hs
1000240dc:     	tbnz	w13, #0x0, 0x10002429c <object::read::archive::parse_sysv_extended_name+0x220>
1000240e0:     	sub	x1, x1, #0x1
1000240e4:     	tbz	w12, #0x0, 0x1000240a0 <object::read::archive::parse_sysv_extended_name+0x24>
1000240e8:     	b	0x10002429c <object::read::archive::parse_sysv_extended_name+0x220>
1000240ec:     	subs	x1, x3, x10
1000240f0:     	b.lo	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240f4:     	b.ls	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240f8:     	add	x9, x2, x10
1000240fc:     	cmp	x1, #0xf
100024100:     	b.hi	0x100024130 <object::read::archive::parse_sysv_extended_name+0xb4>
100024104:     	mov	x11, x1
100024108:     	mov	x10, x9
10002410c:     	ldrb	w8, [x10]
100024110:     	cmp	w8, #0x0
100024114:     	ccmp	w8, #0xa, #0x4, ne
100024118:     	b.eq	0x100024160 <object::read::archive::parse_sysv_extended_name+0xe4>
10002411c:     	mov	x0, #0x0                ; =0
100024120:     	add	x10, x10, #0x1
100024124:     	subs	x11, x11, #0x1
100024128:     	b.ne	0x10002410c <object::read::archive::parse_sysv_extended_name+0x90>
10002412c:     	b	0x10002429c <object::read::archive::parse_sysv_extended_name+0x220>
100024130:     	ldr	q0, [x9]
100024134:     	movi.16b	v1, #0xa
100024138:     	cmeq.16b	v1, v0, v1
10002413c:     	cmeq.16b	v0, v0, #0
100024140:     	orr.16b	v0, v1, v0
100024144:     	shrn.8b	v0, v0, #0x4
100024148:     	fmov	x8, d0
10002414c:     	ands	x8, x8, #0x8888888888888888
100024150:     	b.eq	0x100024198 <object::read::archive::parse_sysv_extended_name+0x11c>
100024154:     	rbit	x8, x8
100024158:     	clz	x8, x8
10002415c:     	add	x10, x9, x8, lsr #2
100024160:     	sub	x8, x10, x9
100024164:     	cmp	x8, x1
100024168:     	b.hs	0x1000242f8 <object::read::archive::parse_sysv_extended_name+0x27c>
10002416c:     	ldrb	w10, [x9, x8]
100024170:     	cmp	w10, #0xa
100024174:     	b.ne	0x100024190 <object::read::archive::parse_sysv_extended_name+0x114>
100024178:     	cbz	x8, 0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
10002417c:     	sub	x8, x8, #0x1
100024180:     	ldrb	w10, [x9, x8]
100024184:     	cmp	w10, #0x2f
100024188:     	csel	x0, x9, xzr, eq
10002418c:     	b	0x10002429c <object::read::archive::parse_sysv_extended_name+0x220>
100024190:     	mov	x0, x9
100024194:     	b	0x10002429c <object::read::archive::parse_sysv_extended_name+0x220>
100024198:     	add	x8, x2, x3
10002419c:     	and	x12, x9, #0xf
1000241a0:     	mov	w11, #0x10              ; =16
1000241a4:     	sub	x13, x11, x12
1000241a8:     	add	x11, x9, x13
1000241ac:     	cmp	x1, #0x20
1000241b0:     	b.lo	0x100024220 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241b4:     	sub	x14, x3, #0x20
1000241b8:     	add	x13, x13, x10
1000241bc:     	cmp	x13, x14
1000241c0:     	b.gt	0x100024220 <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241c4:     	sub	x11, x8, #0x20
1000241c8:     	sub	x10, x10, x12
1000241cc:     	add	x10, x2, x10
1000241d0:     	add	x10, x10, #0x20
1000241d4:     	movi.16b	v0, #0xa
1000241d8:     	mov	x12, x10
1000241dc:     	ldr	q1, [x12, #-0x10]!
1000241e0:     	ldr	q2, [x10]
1000241e4:     	cmeq.16b	v3, v1, v0
1000241e8:     	cmeq.16b	v4, v2, v0
1000241ec:     	cmeq.16b	v1, v1, #0
1000241f0:     	cmeq.16b	v5, v2, #0
1000241f4:     	orr.16b	v2, v1, v3
1000241f8:     	orr.16b	v1, v5, v4
1000241fc:     	orr.16b	v3, v1, v2
100024200:     	umaxp.16b	v3, v3, v3
100024204:     	fmov	x13, d3
100024208:     	cbnz	x13, 0x1000242a8 <object::read::archive::parse_sysv_extended_name+0x22c>
10002420c:     	add	x10, x10, #0x20
100024210:     	add	x12, x12, #0x20
100024214:     	cmp	x12, x11
100024218:     	b.ls	0x1000241d8 <object::read::archive::parse_sysv_extended_name+0x15c>
10002421c:     	sub	x11, x10, #0x10
100024220:     	sub	x10, x8, #0x10
100024224:     	cmp	x11, x10
100024228:     	b.hi	0x10002425c <object::read::archive::parse_sysv_extended_name+0x1e0>
10002422c:     	movi.16b	v0, #0xa
100024230:     	ldr	q1, [x11]
100024234:     	cmeq.16b	v2, v1, v0
100024238:     	cmeq.16b	v1, v1, #0
10002423c:     	orr.16b	v1, v1, v2
100024240:     	shrn.8b	v1, v1, #0x4
100024244:     	fmov	x12, d1
100024248:     	ands	x12, x12, #0x8888888888888888
10002424c:     	b.ne	0x1000242cc <object::read::archive::parse_sysv_extended_name+0x250>
100024250:     	add	x11, x11, #0x10
100024254:     	cmp	x11, x10
100024258:     	b.ls	0x100024230 <object::read::archive::parse_sysv_extended_name+0x1b4>
10002425c:     	cmp	x11, x8
100024260:     	b.hs	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
100024264:     	ldr	q0, [x8, #-0x10]!
100024268:     	movi.16b	v1, #0xa
10002426c:     	cmeq.16b	v1, v0, v1
100024270:     	cmeq.16b	v0, v0, #0
100024274:     	orr.16b	v0, v0, v1
100024278:     	shrn.8b	v0, v0, #0x4
10002427c:     	fmov	x10, d0
100024280:     	ands	x10, x10, #0x8888888888888888
100024284:     	b.eq	0x100024298 <object::read::archive::parse_sysv_extended_name+0x21c>
100024288:     	rbit	x10, x10
10002428c:     	clz	x10, x10
100024290:     	add	x10, x8, x10, lsr #2
100024294:     	b	0x100024160 <object::read::archive::parse_sysv_extended_name+0xe4>
100024298:     	mov	x0, #0x0                ; =0
10002429c:     	mov	x1, x8
1000242a0:     	ldp	x29, x30, [sp], #0x10
1000242a4:     	ret
1000242a8:     	shrn.8b	v0, v2, #0x4
1000242ac:     	fmov	x8, d0
1000242b0:     	ands	x8, x8, #0x8888888888888888
1000242b4:     	b.eq	0x1000242dc <object::read::archive::parse_sysv_extended_name+0x260>
1000242b8:     	rbit	x8, x8
1000242bc:     	clz	x8, x8
1000242c0:     	add	x8, x10, x8, lsr #2
1000242c4:     	sub	x10, x8, #0x10
1000242c8:     	b	0x100024160 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242cc:     	rbit	x8, x12
1000242d0:     	clz	x8, x8
1000242d4:     	add	x10, x11, x8, lsr #2
1000242d8:     	b	0x100024160 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242dc:     	shrn.8b	v0, v1, #0x4
1000242e0:     	fmov	x8, d0
1000242e4:     	and	x8, x8, #0x8888888888888888
1000242e8:     	rbit	x8, x8
1000242ec:     	clz	x8, x8
1000242f0:     	add	x10, x10, x8, lsr #2
1000242f4:     	b	0x100024160 <object::read::archive::parse_sysv_extended_name+0xe4>
1000242f8:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
1000242fc:     	add	x2, x2, #0x58
100024300:     	mov	x0, x8
100024304:     	bl	0x100034ee4 <core::panicking::panic_bounds_check>
