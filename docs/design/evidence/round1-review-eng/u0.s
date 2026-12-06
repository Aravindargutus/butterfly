00000001000009cc <u::u>:
; u::u():
; review-eng/u.rs:1
1000009cc:     	sub	sp, sp, #0x40
1000009d0:     	stp	x29, x30, [sp, #0x30]
1000009d4:     	add	x29, sp, #0x30
1000009d8:     	str	w0, [sp, #0x10]
1000009dc:     	str	w1, [sp, #0xc]
1000009e0:     	str	w0, [sp, #0x18]
1000009e4:     	stur	w1, [x29, #-0x14]
1000009e8:     	adrp	x0, 0x100036000 <GCC_except_table493+0xd0>
1000009ec:     	add	x0, x0, #0x990
1000009f0:     	mov	x8, x0
1000009f4:     	stur	x8, [x29, #-0x10]
1000009f8:     	mov	w8, #0x6                ; =6
1000009fc:     	mov	x1, x8
100000a00:     	stur	x1, [x29, #-0x8]
100000a04:     	bl	0x100000ab0 <<str>::len>
100000a08:     	ldr	w8, [sp, #0x10]
100000a0c:     	subs	x8, x0, w8, sxtw
100000a10:     	b.hi	0x100000a24 <u::u+0x58>
100000a14:     	b	0x100000a18 <u::u+0x4c>
100000a18:     	mov	w8, #0x2                ; =2
100000a1c:     	str	w8, [sp, #0x14]
100000a20:     	b	0x100000a40 <u::u+0x74>
100000a24:     	ldr	w8, [sp, #0xc]
; review-eng/u.rs:1
100000a28:     	subs	w8, w8, #0x0
100000a2c:     	b.le	0x100000a18 <u::u+0x4c>
100000a30:     	b	0x100000a34 <u::u+0x68>
100000a34:     	mov	w8, #0x1                ; =1
100000a38:     	str	w8, [sp, #0x14]
100000a3c:     	b	0x100000a40 <u::u+0x74>
100000a40:     	ldr	w0, [sp, #0x14]
100000a44:     	ldp	x29, x30, [sp, #0x30]
100000a48:     	add	sp, sp, #0x40
100000a4c:     	ret

0000000100000a50 <u::main>:
; u::main():
; review-eng/u.rs:2
100000a50:     	sub	sp, sp, #0x50
100000a54:     	stp	x29, x30, [sp, #0x40]
100000a58:     	add	x29, sp, #0x40
100000a5c:     	mov	w0, #0x1                ; =1
100000a60:     	bl	0x100000930 <core::hint::black_box::<i32>>
100000a64:     	mov	w1, #0x2                ; =2
100000a68:     	bl	0x1000009cc <u::u>
100000a6c:     	mov	x8, x0
100000a70:     	add	x0, sp, #0xc
100000a74:     	str	w8, [sp, #0xc]
100000a78:     	mov	x8, x0
100000a7c:     	stur	x8, [x29, #-0x8]
100000a80:     	sub	x8, x29, #0x18
100000a84:     	bl	0x100000888 <<core::fmt::rt::Argument>::new_display::<i32>>
100000a88:     	ldur	q0, [x29, #-0x18]
100000a8c:     	add	x1, sp, #0x10
100000a90:     	str	q0, [sp, #0x10]
100000a94:     	adrp	x0, 0x100039000 <core::unicode::unicode_data::grapheme_extend::OFFSETS+0x982>
100000a98:     	add	x0, x0, #0x714
100000a9c:     	bl	0x1000008b4 <<core::fmt::Arguments>::new::<4, 1>>
100000aa0:     	bl	0x10001b354 <std::io::stdio::_print>
100000aa4:     	ldp	x29, x30, [sp, #0x40]
100000aa8:     	add	sp, sp, #0x50
100000aac:     	ret

0000000100023f60 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100023f60:     	stp	x29, x30, [sp, #-0x10]!
100023f64:     	mov	x29, sp
100023f68:     	mov	x8, x1
100023f6c:     	cbz	x1, 0x100023f84 <object::read::archive::parse_u64_digits+0x24>
100023f70:     	ldrb	w9, [x0]
100023f74:     	cmp	w9, #0x20
100023f78:     	b.ne	0x100023f94 <object::read::archive::parse_u64_digits+0x34>
100023f7c:     	mov	x9, #0x0                ; =0
100023f80:     	b	0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100023f84:     	sub	w9, w2, #0x2
100023f88:     	cmp	w9, #0x23
100023f8c:     	b.lo	0x100023fa0 <object::read::archive::parse_u64_digits+0x40>
100023f90:     	b	0x100024084 <object::read::archive::parse_u64_digits+0x124>
100023f94:     	sub	w9, w2, #0x2
100023f98:     	cmp	w9, #0x22
100023f9c:     	b.hi	0x100024078 <object::read::archive::parse_u64_digits+0x118>
100023fa0:     	mov	w10, w2
100023fa4:     	cmp	w2, #0xa
100023fa8:     	b.ls	0x100024010 <object::read::archive::parse_u64_digits+0xb0>
100023fac:     	mov	x11, #0x0               ; =0
100023fb0:     	mov	x1, x11
100023fb4:     	cbz	x8, 0x100024060 <object::read::archive::parse_u64_digits+0x100>
100023fb8:     	ldrb	w9, [x0], #0x1
100023fbc:     	cmp	w9, #0x20
100023fc0:     	b.eq	0x100024060 <object::read::archive::parse_u64_digits+0x100>
100023fc4:     	sub	w11, w9, #0x41
100023fc8:     	and	w11, w11, #0xffffffdf
100023fcc:     	add	w11, w11, #0xa
100023fd0:     	sub	w12, w9, #0x30
100023fd4:     	cmp	w9, #0x39
100023fd8:     	csel	w11, w11, w12, hi
100023fdc:     	cmp	w11, w2
100023fe0:     	b.hs	0x100024068 <object::read::archive::parse_u64_digits+0x108>
100023fe4:     	mov	x9, #0x0                ; =0
100023fe8:     	umulh	x12, x1, x10
100023fec:     	cmp	xzr, x12
100023ff0:     	cset	w13, ne
100023ff4:     	mul	x12, x1, x10
100023ff8:     	adds	x11, x12, w11, uxtw
100023ffc:     	cset	w12, hs
100024000:     	tbnz	w13, #0x0, 0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024004:     	sub	x8, x8, #0x1
100024008:     	tbz	w12, #0x0, 0x100023fb0 <object::read::archive::parse_u64_digits+0x50>
10002400c:     	b	0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024010:     	mov	x11, #0x0               ; =0
100024014:     	mov	x1, x11
100024018:     	cbz	x8, 0x100024060 <object::read::archive::parse_u64_digits+0x100>
10002401c:     	ldrb	w9, [x0], #0x1
100024020:     	cmp	w9, #0x20
100024024:     	b.eq	0x100024060 <object::read::archive::parse_u64_digits+0x100>
100024028:     	sub	w11, w9, #0x30
10002402c:     	cmp	w11, w2
100024030:     	b.hs	0x100024068 <object::read::archive::parse_u64_digits+0x108>
100024034:     	mov	x9, #0x0                ; =0
100024038:     	umulh	x12, x1, x10
10002403c:     	cmp	xzr, x12
100024040:     	cset	w13, ne
100024044:     	mul	x12, x1, x10
100024048:     	adds	x11, x12, w11, uxtw
10002404c:     	cset	w12, hs
100024050:     	tbnz	w13, #0x0, 0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024054:     	sub	x8, x8, #0x1
100024058:     	tbz	w12, #0x0, 0x100024014 <object::read::archive::parse_u64_digits+0xb4>
10002405c:     	b	0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024060:     	mov	w9, #0x1                ; =1
100024064:     	b	0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024068:     	mov	x9, #0x0                ; =0
10002406c:     	mov	x0, x9
100024070:     	ldp	x29, x30, [sp], #0x10
100024074:     	ret
100024078:     	ldrb	w8, [x0]
10002407c:     	cmp	w8, #0x20
100024080:     	b.ne	0x100024090 <object::read::archive::parse_u64_digits+0x130>
100024084:     	mov	x1, #0x0                ; =0
100024088:     	mov	w9, #0x1                ; =1
10002408c:     	b	0x10002406c <object::read::archive::parse_u64_digits+0x10c>
100024090:     	adrp	x0, 0x100038000 <dyld_stub_binder+0x100038000>
100024094:     	add	x0, x0, #0x10d
100024098:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
10002409c:     	add	x2, x2, #0x40
1000240a0:     	mov	w1, #0x8f               ; =143
1000240a4:     	bl	0x10003504c <core::panicking::panic_fmt>

00000001000240a8 <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
1000240a8:     	stp	x29, x30, [sp, #-0x10]!
1000240ac:     	mov	x29, sp
1000240b0:     	mov	x9, x0
1000240b4:     	cbz	x1, 0x1000240c4 <object::read::archive::parse_sysv_extended_name+0x1c>
1000240b8:     	ldrb	w8, [x9]
1000240bc:     	cmp	w8, #0x20
1000240c0:     	b.eq	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240c4:     	mov	x10, #0x0               ; =0
1000240c8:     	mov	w11, #0xa               ; =10
1000240cc:     	cbz	x1, 0x100024118 <object::read::archive::parse_sysv_extended_name+0x70>
1000240d0:     	ldrb	w8, [x9], #0x1
1000240d4:     	cmp	w8, #0x20
1000240d8:     	b.eq	0x100024118 <object::read::archive::parse_sysv_extended_name+0x70>
1000240dc:     	sub	w8, w8, #0x30
1000240e0:     	cmp	w8, #0x9
1000240e4:     	b.hi	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000240e8:     	mov	x0, #0x0                ; =0
1000240ec:     	umulh	x12, x10, x11
1000240f0:     	cmp	xzr, x12
1000240f4:     	cset	w13, ne
1000240f8:     	add	x10, x10, x10, lsl #2
1000240fc:     	lsl	x10, x10, #1
100024100:     	adds	x10, x10, w8, uxtw
100024104:     	cset	w12, hs
100024108:     	tbnz	w13, #0x0, 0x1000242c8 <object::read::archive::parse_sysv_extended_name+0x220>
10002410c:     	sub	x1, x1, #0x1
100024110:     	tbz	w12, #0x0, 0x1000240cc <object::read::archive::parse_sysv_extended_name+0x24>
100024114:     	b	0x1000242c8 <object::read::archive::parse_sysv_extended_name+0x220>
100024118:     	subs	x1, x3, x10
10002411c:     	b.lo	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024120:     	b.ls	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024124:     	add	x9, x2, x10
100024128:     	cmp	x1, #0xf
10002412c:     	b.hi	0x10002415c <object::read::archive::parse_sysv_extended_name+0xb4>
100024130:     	mov	x11, x1
100024134:     	mov	x10, x9
100024138:     	ldrb	w8, [x10]
10002413c:     	cmp	w8, #0x0
100024140:     	ccmp	w8, #0xa, #0x4, ne
100024144:     	b.eq	0x10002418c <object::read::archive::parse_sysv_extended_name+0xe4>
100024148:     	mov	x0, #0x0                ; =0
10002414c:     	add	x10, x10, #0x1
100024150:     	subs	x11, x11, #0x1
100024154:     	b.ne	0x100024138 <object::read::archive::parse_sysv_extended_name+0x90>
100024158:     	b	0x1000242c8 <object::read::archive::parse_sysv_extended_name+0x220>
10002415c:     	ldr	q0, [x9]
100024160:     	movi.16b	v1, #0xa
100024164:     	cmeq.16b	v1, v0, v1
100024168:     	cmeq.16b	v0, v0, #0
10002416c:     	orr.16b	v0, v1, v0
100024170:     	shrn.8b	v0, v0, #0x4
100024174:     	fmov	x8, d0
100024178:     	ands	x8, x8, #0x8888888888888888
10002417c:     	b.eq	0x1000241c4 <object::read::archive::parse_sysv_extended_name+0x11c>
100024180:     	rbit	x8, x8
100024184:     	clz	x8, x8
100024188:     	add	x10, x9, x8, lsr #2
10002418c:     	sub	x8, x10, x9
100024190:     	cmp	x8, x1
100024194:     	b.hs	0x100024324 <object::read::archive::parse_sysv_extended_name+0x27c>
100024198:     	ldrb	w10, [x9, x8]
10002419c:     	cmp	w10, #0xa
1000241a0:     	b.ne	0x1000241bc <object::read::archive::parse_sysv_extended_name+0x114>
1000241a4:     	cbz	x8, 0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000241a8:     	sub	x8, x8, #0x1
1000241ac:     	ldrb	w10, [x9, x8]
1000241b0:     	cmp	w10, #0x2f
1000241b4:     	csel	x0, x9, xzr, eq
1000241b8:     	b	0x1000242c8 <object::read::archive::parse_sysv_extended_name+0x220>
1000241bc:     	mov	x0, x9
1000241c0:     	b	0x1000242c8 <object::read::archive::parse_sysv_extended_name+0x220>
1000241c4:     	add	x8, x2, x3
1000241c8:     	and	x12, x9, #0xf
1000241cc:     	mov	w11, #0x10              ; =16
1000241d0:     	sub	x13, x11, x12
1000241d4:     	add	x11, x9, x13
1000241d8:     	cmp	x1, #0x20
1000241dc:     	b.lo	0x10002424c <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241e0:     	sub	x14, x3, #0x20
1000241e4:     	add	x13, x13, x10
1000241e8:     	cmp	x13, x14
1000241ec:     	b.gt	0x10002424c <object::read::archive::parse_sysv_extended_name+0x1a4>
1000241f0:     	sub	x11, x8, #0x20
1000241f4:     	sub	x10, x10, x12
1000241f8:     	add	x10, x2, x10
1000241fc:     	add	x10, x10, #0x20
100024200:     	movi.16b	v0, #0xa
100024204:     	mov	x12, x10
100024208:     	ldr	q1, [x12, #-0x10]!
10002420c:     	ldr	q2, [x10]
100024210:     	cmeq.16b	v3, v1, v0
100024214:     	cmeq.16b	v4, v2, v0
100024218:     	cmeq.16b	v1, v1, #0
10002421c:     	cmeq.16b	v5, v2, #0
100024220:     	orr.16b	v2, v1, v3
100024224:     	orr.16b	v1, v5, v4
100024228:     	orr.16b	v3, v1, v2
10002422c:     	umaxp.16b	v3, v3, v3
100024230:     	fmov	x13, d3
100024234:     	cbnz	x13, 0x1000242d4 <object::read::archive::parse_sysv_extended_name+0x22c>
100024238:     	add	x10, x10, #0x20
10002423c:     	add	x12, x12, #0x20
100024240:     	cmp	x12, x11
100024244:     	b.ls	0x100024204 <object::read::archive::parse_sysv_extended_name+0x15c>
100024248:     	sub	x11, x10, #0x10
10002424c:     	sub	x10, x8, #0x10
100024250:     	cmp	x11, x10
100024254:     	b.hi	0x100024288 <object::read::archive::parse_sysv_extended_name+0x1e0>
100024258:     	movi.16b	v0, #0xa
10002425c:     	ldr	q1, [x11]
100024260:     	cmeq.16b	v2, v1, v0
100024264:     	cmeq.16b	v1, v1, #0
100024268:     	orr.16b	v1, v1, v2
10002426c:     	shrn.8b	v1, v1, #0x4
100024270:     	fmov	x12, d1
100024274:     	ands	x12, x12, #0x8888888888888888
100024278:     	b.ne	0x1000242f8 <object::read::archive::parse_sysv_extended_name+0x250>
10002427c:     	add	x11, x11, #0x10
100024280:     	cmp	x11, x10
100024284:     	b.ls	0x10002425c <object::read::archive::parse_sysv_extended_name+0x1b4>
100024288:     	cmp	x11, x8
10002428c:     	b.hs	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
100024290:     	ldr	q0, [x8, #-0x10]!
100024294:     	movi.16b	v1, #0xa
100024298:     	cmeq.16b	v1, v0, v1
10002429c:     	cmeq.16b	v0, v0, #0
1000242a0:     	orr.16b	v0, v0, v1
1000242a4:     	shrn.8b	v0, v0, #0x4
1000242a8:     	fmov	x10, d0
1000242ac:     	ands	x10, x10, #0x8888888888888888
1000242b0:     	b.eq	0x1000242c4 <object::read::archive::parse_sysv_extended_name+0x21c>
1000242b4:     	rbit	x10, x10
1000242b8:     	clz	x10, x10
1000242bc:     	add	x10, x8, x10, lsr #2
1000242c0:     	b	0x10002418c <object::read::archive::parse_sysv_extended_name+0xe4>
1000242c4:     	mov	x0, #0x0                ; =0
1000242c8:     	mov	x1, x8
1000242cc:     	ldp	x29, x30, [sp], #0x10
1000242d0:     	ret
1000242d4:     	shrn.8b	v0, v2, #0x4
1000242d8:     	fmov	x8, d0
1000242dc:     	ands	x8, x8, #0x8888888888888888
1000242e0:     	b.eq	0x100024308 <object::read::archive::parse_sysv_extended_name+0x260>
1000242e4:     	rbit	x8, x8
1000242e8:     	clz	x8, x8
1000242ec:     	add	x8, x10, x8, lsr #2
1000242f0:     	sub	x10, x8, #0x10
1000242f4:     	b	0x10002418c <object::read::archive::parse_sysv_extended_name+0xe4>
1000242f8:     	rbit	x8, x12
1000242fc:     	clz	x8, x8
100024300:     	add	x10, x11, x8, lsr #2
100024304:     	b	0x10002418c <object::read::archive::parse_sysv_extended_name+0xe4>
100024308:     	shrn.8b	v0, v1, #0x4
10002430c:     	fmov	x8, d0
100024310:     	and	x8, x8, #0x8888888888888888
100024314:     	rbit	x8, x8
100024318:     	clz	x8, x8
10002431c:     	add	x10, x10, x8, lsr #2
100024320:     	b	0x10002418c <object::read::archive::parse_sysv_extended_name+0xe4>
100024324:     	adrp	x2, 0x100045000 <dyld_stub_binder+0x100045000>
100024328:     	add	x2, x2, #0x58
10002432c:     	mov	x0, x8
100024330:     	bl	0x100034edc <core::panicking::panic_bounds_check>
