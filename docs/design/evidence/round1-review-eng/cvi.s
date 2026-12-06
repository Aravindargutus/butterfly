0000000100000d70 <cv::m>:
; cv::m():
; review-eng/cv.rs:4
100000d70:     	sub	sp, sp, #0x20
100000d74:     	str	w0, [sp, #0xc]
100000d78:     	str	w1, [sp, #0x10]
100000d7c:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000d80:     	add	x9, x9, #0x2f8
100000d84:     	str	w0, [sp, #0x18]
100000d88:     	str	w1, [sp, #0x1c]
; review-eng/cv.rs:1
100000d8c:     	mov	w8, #0x1                ; =1
100000d90:     	ldadd	x8, x8, [x9]
100000d94:     	subs	w8, w0, #0x0
100000d98:     	b.gt	0x100000da4 <cv::m+0x34>
100000d9c:     	b	0x100000da0 <cv::m+0x30>
100000da0:     	b	0x100000dc8 <cv::m+0x58>
100000da4:     	ldr	w8, [sp, #0xc]
; review-eng/cv.rs:1
100000da8:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000dac:     	add	x9, x9, #0x2f8
100000db0:     	add	x10, x9, #0x8
100000db4:     	mov	w9, #0x1                ; =1
100000db8:     	ldadd	x9, x9, [x10]
100000dbc:     	subs	w8, w8, #0xa
100000dc0:     	b.lt	0x100000ddc <cv::m+0x6c>
100000dc4:     	b	0x100000dd8 <cv::m+0x68>
100000dc8:     	ldr	w8, [sp, #0x10]
; review-eng/cv.rs:4
100000dcc:     	subs	w8, w8, #0x5
100000dd0:     	b.eq	0x100000e00 <cv::m+0x90>
100000dd4:     	b	0x100000df4 <cv::m+0x84>
100000dd8:     	b	0x100000dc8 <cv::m+0x58>
; review-eng/cv.rs:4
100000ddc:     	adrp	x8, 0x100050000 <dyld_stub_binder+0x100050000>
100000de0:     	add	x8, x8, #0x2f8
100000de4:     	add	x9, x8, #0x10
100000de8:     	mov	w8, #0x1                ; =1
100000dec:     	ldadd	x8, x8, [x9]
100000df0:     	b	0x100000e24 <cv::m+0xb4>
100000df4:     	mov	w8, #0x4                ; =4
100000df8:     	str	w8, [sp, #0x14]
100000dfc:     	b	0x100000e18 <cv::m+0xa8>
100000e00:     	adrp	x8, 0x100050000 <dyld_stub_binder+0x100050000>
100000e04:     	add	x8, x8, #0x2f8
100000e08:     	add	x9, x8, #0x18
100000e0c:     	mov	w8, #0x1                ; =1
100000e10:     	ldadd	x8, x8, [x9]
100000e14:     	b	0x100000e24 <cv::m+0xb4>
100000e18:     	ldr	w0, [sp, #0x14]
100000e1c:     	add	sp, sp, #0x20
100000e20:     	ret
100000e24:     	mov	w8, #0x3                ; =3
100000e28:     	str	w8, [sp, #0x14]
100000e2c:     	b	0x100000e18 <cv::m+0xa8>

0000000100000e30 <cv::u>:
; cv::u():
; review-eng/cv.rs:2
100000e30:     	sub	sp, sp, #0x40
100000e34:     	stp	x29, x30, [sp, #0x30]
100000e38:     	add	x29, sp, #0x30
100000e3c:     	str	w0, [sp, #0x10]
100000e40:     	str	w1, [sp, #0xc]
100000e44:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000e48:     	add	x9, x9, #0x318
100000e4c:     	str	w0, [sp, #0x18]
100000e50:     	stur	w1, [x29, #-0x14]
100000e54:     	adrp	x0, 0x10003b000 <core::panicking::assert_failed_inner+0x20>
100000e58:     	add	x0, x0, #0xbc0
100000e5c:     	mov	x8, x0
100000e60:     	stur	x8, [x29, #-0x10]
100000e64:     	mov	w8, #0x6                ; =6
100000e68:     	mov	x1, x8
100000e6c:     	stur	x1, [x29, #-0x8]
100000e70:     	mov	w8, #0x1                ; =1
100000e74:     	ldadd	x8, x8, [x9]
100000e78:     	bl	0x100001060 <<str>::len>
100000e7c:     	ldr	w8, [sp, #0x10]
100000e80:     	subs	x8, x0, w8, sxtw
100000e84:     	b.hi	0x100000e90 <cv::u+0x60>
100000e88:     	b	0x100000e8c <cv::u+0x5c>
100000e8c:     	b	0x100000eb4 <cv::u+0x84>
100000e90:     	ldr	w8, [sp, #0xc]
; review-eng/cv.rs:2
100000e94:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000e98:     	add	x9, x9, #0x318
100000e9c:     	add	x10, x9, #0x8
100000ea0:     	mov	w9, #0x1                ; =1
100000ea4:     	ldadd	x9, x9, [x10]
100000ea8:     	subs	w8, w8, #0x0
100000eac:     	b.gt	0x100000ec4 <cv::u+0x94>
100000eb0:     	b	0x100000ec0 <cv::u+0x90>
100000eb4:     	mov	w8, #0x2                ; =2
100000eb8:     	str	w8, [sp, #0x14]
100000ebc:     	b	0x100000ee4 <cv::u+0xb4>
100000ec0:     	b	0x100000eb4 <cv::u+0x84>
; review-eng/cv.rs:2
100000ec4:     	adrp	x8, 0x100050000 <dyld_stub_binder+0x100050000>
100000ec8:     	add	x8, x8, #0x318
100000ecc:     	add	x9, x8, #0x10
100000ed0:     	mov	w8, #0x1                ; =1
100000ed4:     	ldadd	x8, x8, [x9]
100000ed8:     	mov	w8, #0x1                ; =1
100000edc:     	str	w8, [sp, #0x14]
100000ee0:     	b	0x100000ee4 <cv::u+0xb4>
100000ee4:     	ldr	w0, [sp, #0x14]
100000ee8:     	ldp	x29, x30, [sp, #0x30]
100000eec:     	add	sp, sp, #0x40
100000ef0:     	ret

0000000100000ef4 <cv::v>:
; cv::v():
; review-eng/cv.rs:3
100000ef4:     	sub	sp, sp, #0x10
100000ef8:     	str	w1, [sp]
100000efc:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000f00:     	add	x9, x9, #0x330
100000f04:     	str	w0, [sp, #0x8]
100000f08:     	str	w1, [sp, #0xc]
100000f0c:     	mov	w8, #0x1                ; =1
100000f10:     	ldadd	x8, x8, [x9]
100000f14:     	subs	w8, w0, #0x0
100000f18:     	b.gt	0x100000f28 <cv::v+0x34>
100000f1c:     	b	0x100000f20 <cv::v+0x2c>
100000f20:     	strb	wzr, [sp, #0x7]
100000f24:     	b	0x100000f58 <cv::v+0x64>
100000f28:     	ldr	w8, [sp]
; review-eng/cv.rs:3
100000f2c:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000f30:     	add	x9, x9, #0x330
100000f34:     	add	x10, x9, #0x8
100000f38:     	mov	w9, #0x1                ; =1
100000f3c:     	ldadd	x9, x9, [x10]
100000f40:     	subs	w8, w8, #0xa
100000f44:     	cset	w8, lt
100000f48:     	strb	w8, [sp, #0x7]
100000f4c:     	ldrb	w8, [sp, #0x7]
100000f50:     	tbnz	w8, #0x0, 0x100000f6c <cv::v+0x78>
100000f54:     	b	0x100000f68 <cv::v+0x74>
100000f58:     	ldrb	w8, [sp, #0x7]
100000f5c:     	and	w0, w8, #0x1
100000f60:     	add	sp, sp, #0x10
100000f64:     	ret
100000f68:     	b	0x100000f58 <cv::v+0x64>
100000f6c:     	adrp	x8, 0x100050000 <dyld_stub_binder+0x100050000>
100000f70:     	add	x8, x8, #0x330
100000f74:     	add	x9, x8, #0x10
100000f78:     	mov	w8, #0x1                ; =1
100000f7c:     	ldadd	x8, x8, [x9]
100000f80:     	b	0x100000f58 <cv::v+0x64>

0000000100000f84 <cv::main>:
; cv::main():
; review-eng/cv.rs:5
100000f84:     	sub	sp, sp, #0xc0
100000f88:     	stp	x29, x30, [sp, #0xb0]
100000f8c:     	add	x29, sp, #0xb0
100000f90:     	mov	w8, #0x1                ; =1
100000f94:     	adrp	x9, 0x100050000 <dyld_stub_binder+0x100050000>
100000f98:     	add	x9, x9, #0x348
100000f9c:     	ldadd	x8, x8, [x9]
100000fa0:     	mov	w0, #0x1                ; =1
100000fa4:     	bl	0x100000cd4 <core::hint::black_box::<i32>>
100000fa8:     	str	w0, [sp, #0x4]
100000fac:     	stur	w0, [x29, #-0x4]
100000fb0:     	mov	w1, #0x2                ; =2
100000fb4:     	bl	0x100000e30 <cv::u>
100000fb8:     	ldr	w1, [sp, #0x4]
100000fbc:     	add	x8, sp, #0x34
100000fc0:     	str	x8, [sp, #0x8]
100000fc4:     	str	w0, [sp, #0x34]
100000fc8:     	mov	x0, x1
100000fcc:     	bl	0x100000ef4 <cv::v>
100000fd0:     	ldr	w1, [sp, #0x4]
100000fd4:     	add	x8, sp, #0x3b
100000fd8:     	str	x8, [sp, #0x10]
100000fdc:     	strb	w0, [sp, #0x3b]
100000fe0:     	mov	x0, x1
100000fe4:     	bl	0x100000d70 <cv::m>
100000fe8:     	ldr	x10, [sp, #0x8]
100000fec:     	ldr	x9, [sp, #0x10]
100000ff0:     	add	x8, sp, #0x3c
100000ff4:     	str	w0, [sp, #0x3c]
100000ff8:     	str	x10, [sp, #0x18]
100000ffc:     	str	x9, [sp, #0x20]
100001000:     	str	x8, [sp, #0x28]
100001004:     	ldr	x0, [sp, #0x18]
100001008:     	sub	x8, x29, #0x38
10000100c:     	bl	0x100000c2c <<core::fmt::rt::Argument>::new_display::<i32>>
100001010:     	ldr	x0, [sp, #0x20]
100001014:     	sub	x8, x29, #0x28
100001018:     	bl	0x100000c00 <<core::fmt::rt::Argument>::new_display::<bool>>
10000101c:     	ldr	x0, [sp, #0x28]
100001020:     	sub	x8, x29, #0x18
100001024:     	bl	0x100000c2c <<core::fmt::rt::Argument>::new_display::<i32>>
100001028:     	ldur	q0, [x29, #-0x38]
10000102c:     	add	x1, sp, #0x40
100001030:     	str	q0, [sp, #0x40]
100001034:     	ldur	q0, [x29, #-0x28]
100001038:     	str	q0, [sp, #0x50]
10000103c:     	ldur	q0, [x29, #-0x18]
100001040:     	str	q0, [sp, #0x60]
100001044:     	adrp	x0, 0x10003e000 <core::unicode::unicode_data::cf::OFFSETS+0x88>
100001048:     	add	x0, x0, #0xb88
10000104c:     	bl	0x100000c58 <<core::fmt::Arguments>::new::<10, 3>>
100001050:     	bl	0x10001edbc <std::io::stdio::_print>
100001054:     	ldp	x29, x30, [sp, #0xb0]
100001058:     	add	sp, sp, #0xc0
10000105c:     	ret

0000000100028ef0 <object::read::archive::parse_u64_digits>:
; object::read::archive::parse_u64_digits():
100028ef0:     	stp	x29, x30, [sp, #-0x10]!
100028ef4:     	mov	x29, sp
100028ef8:     	mov	x8, x1
100028efc:     	cbz	x1, 0x100028f14 <object::read::archive::parse_u64_digits+0x24>
100028f00:     	ldrb	w9, [x0]
100028f04:     	cmp	w9, #0x20
100028f08:     	b.ne	0x100028f24 <object::read::archive::parse_u64_digits+0x34>
100028f0c:     	mov	x9, #0x0                ; =0
100028f10:     	b	0x100029018 <object::read::archive::parse_u64_digits+0x128>
100028f14:     	sub	w9, w2, #0x2
100028f18:     	cmp	w9, #0x23
100028f1c:     	b.lo	0x100028f30 <object::read::archive::parse_u64_digits+0x40>
100028f20:     	b	0x100029010 <object::read::archive::parse_u64_digits+0x120>
100028f24:     	sub	w9, w2, #0x2
100028f28:     	cmp	w9, #0x22
100028f2c:     	b.hi	0x100029004 <object::read::archive::parse_u64_digits+0x114>
100028f30:     	mov	w10, w2
100028f34:     	cmp	w2, #0xa
100028f38:     	b.ls	0x100028fa4 <object::read::archive::parse_u64_digits+0xb4>
100028f3c:     	cbz	x8, 0x100029010 <object::read::archive::parse_u64_digits+0x120>
100028f40:     	mov	x1, #0x0                ; =0
100028f44:     	ldrb	w9, [x0], #0x1
100028f48:     	cmp	w9, #0x20
100028f4c:     	b.eq	0x100029014 <object::read::archive::parse_u64_digits+0x124>
100028f50:     	sub	w11, w9, #0x41
100028f54:     	and	w11, w11, #0xffffffdf
100028f58:     	add	w11, w11, #0xa
100028f5c:     	sub	w12, w9, #0x30
100028f60:     	cmp	w9, #0x39
100028f64:     	csel	w11, w11, w12, hi
100028f68:     	cmp	w11, w2
100028f6c:     	b.hs	0x100028ffc <object::read::archive::parse_u64_digits+0x10c>
100028f70:     	mov	x9, #0x0                ; =0
100028f74:     	umulh	x12, x1, x10
100028f78:     	cmp	xzr, x12
100028f7c:     	cset	w13, ne
100028f80:     	mul	x12, x1, x10
100028f84:     	adds	x11, x12, w11, uxtw
100028f88:     	cset	w12, hs
100028f8c:     	tbnz	w13, #0x0, 0x100029018 <object::read::archive::parse_u64_digits+0x128>
100028f90:     	tbnz	w12, #0x0, 0x100029018 <object::read::archive::parse_u64_digits+0x128>
100028f94:     	mov	x1, x11
100028f98:     	subs	x8, x8, #0x1
100028f9c:     	b.ne	0x100028f44 <object::read::archive::parse_u64_digits+0x54>
100028fa0:     	b	0x100028ff4 <object::read::archive::parse_u64_digits+0x104>
100028fa4:     	cbz	x8, 0x100029010 <object::read::archive::parse_u64_digits+0x120>
100028fa8:     	mov	x1, #0x0                ; =0
100028fac:     	ldrb	w9, [x0], #0x1
100028fb0:     	cmp	w9, #0x20
100028fb4:     	b.eq	0x100029014 <object::read::archive::parse_u64_digits+0x124>
100028fb8:     	sub	w11, w9, #0x30
100028fbc:     	cmp	w11, w2
100028fc0:     	b.hs	0x100028ffc <object::read::archive::parse_u64_digits+0x10c>
100028fc4:     	mov	x9, #0x0                ; =0
100028fc8:     	umulh	x12, x1, x10
100028fcc:     	cmp	xzr, x12
100028fd0:     	cset	w13, ne
100028fd4:     	mul	x12, x1, x10
100028fd8:     	adds	x11, x12, w11, uxtw
100028fdc:     	cset	w12, hs
100028fe0:     	tbnz	w13, #0x0, 0x100029018 <object::read::archive::parse_u64_digits+0x128>
100028fe4:     	tbnz	w12, #0x0, 0x100029018 <object::read::archive::parse_u64_digits+0x128>
100028fe8:     	mov	x1, x11
100028fec:     	subs	x8, x8, #0x1
100028ff0:     	b.ne	0x100028fac <object::read::archive::parse_u64_digits+0xbc>
100028ff4:     	mov	x1, x11
100028ff8:     	b	0x100029014 <object::read::archive::parse_u64_digits+0x124>
100028ffc:     	mov	x9, #0x0                ; =0
100029000:     	b	0x100029018 <object::read::archive::parse_u64_digits+0x128>
100029004:     	ldrb	w8, [x0]
100029008:     	cmp	w8, #0x20
10002900c:     	b.ne	0x100029024 <object::read::archive::parse_u64_digits+0x134>
100029010:     	mov	x1, #0x0                ; =0
100029014:     	mov	w9, #0x1                ; =1
100029018:     	mov	x0, x9
10002901c:     	ldp	x29, x30, [sp], #0x10
100029020:     	ret
100029024:     	adrp	x0, 0x10003d000 <___llvm_profile_filename+0x1430>
100029028:     	add	x0, x0, #0x149
10002902c:     	adrp	x2, 0x10004c000 <dyld_stub_binder+0x10004c000>
100029030:     	add	x2, x2, #0xe38
100029034:     	mov	w1, #0x8f               ; =143
100029038:     	bl	0x10003b110 <core::panicking::panic_fmt>

000000010002903c <object::read::archive::parse_sysv_extended_name>:
; object::read::archive::parse_sysv_extended_name():
10002903c:     	mov	x8, x0
100029040:     	cbz	x1, 0x100029050 <object::read::archive::parse_sysv_extended_name+0x14>
100029044:     	ldrb	w9, [x8]
100029048:     	cmp	w9, #0x20
10002904c:     	b.eq	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
100029050:     	mov	x11, #0x0               ; =0
100029054:     	cbz	x1, 0x1000290a4 <object::read::archive::parse_sysv_extended_name+0x68>
100029058:     	mov	w10, #0xa               ; =10
10002905c:     	ldrb	w9, [x8], #0x1
100029060:     	cmp	w9, #0x20
100029064:     	b.eq	0x1000290a4 <object::read::archive::parse_sysv_extended_name+0x68>
100029068:     	sub	w9, w9, #0x30
10002906c:     	cmp	w9, #0x9
100029070:     	b.hi	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
100029074:     	mov	x0, #0x0                ; =0
100029078:     	umulh	x12, x11, x10
10002907c:     	cmp	xzr, x12
100029080:     	cset	w13, ne
100029084:     	add	x11, x11, x11, lsl #2
100029088:     	lsl	x11, x11, #1
10002908c:     	adds	x11, x11, w9, uxtw
100029090:     	cset	w12, hs
100029094:     	tbnz	w13, #0x0, 0x1000290e0 <object::read::archive::parse_sysv_extended_name+0xa4>
100029098:     	tbnz	w12, #0x0, 0x1000290e0 <object::read::archive::parse_sysv_extended_name+0xa4>
10002909c:     	subs	x1, x1, #0x1
1000290a0:     	b.ne	0x10002905c <object::read::archive::parse_sysv_extended_name+0x20>
1000290a4:     	subs	x12, x3, x11
1000290a8:     	b.lo	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
1000290ac:     	b.ls	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
1000290b0:     	add	x8, x2, x11
1000290b4:     	cmp	x12, #0xf
1000290b8:     	b.hi	0x1000290e8 <object::read::archive::parse_sysv_extended_name+0xac>
1000290bc:     	mov	x10, x8
1000290c0:     	ldrb	w9, [x10]
1000290c4:     	cmp	w9, #0x0
1000290c8:     	ccmp	w9, #0xa, #0x4, ne
1000290cc:     	b.eq	0x100029118 <object::read::archive::parse_sysv_extended_name+0xdc>
1000290d0:     	mov	x0, #0x0                ; =0
1000290d4:     	add	x10, x10, #0x1
1000290d8:     	subs	x12, x12, #0x1
1000290dc:     	b.ne	0x1000290c0 <object::read::archive::parse_sysv_extended_name+0x84>
1000290e0:     	mov	x1, x9
1000290e4:     	ret
1000290e8:     	ldr	q0, [x8]
1000290ec:     	movi.16b	v1, #0xa
1000290f0:     	cmeq.16b	v1, v0, v1
1000290f4:     	cmeq.16b	v0, v0, #0
1000290f8:     	orr.16b	v0, v1, v0
1000290fc:     	shrn.8b	v0, v0, #0x4
100029100:     	fmov	x9, d0
100029104:     	ands	x9, x9, #0x8888888888888888
100029108:     	b.eq	0x10002914c <object::read::archive::parse_sysv_extended_name+0x110>
10002910c:     	rbit	x9, x9
100029110:     	clz	x9, x9
100029114:     	add	x10, x8, x9, lsr #2
100029118:     	sub	x9, x10, x8
10002911c:     	ldrb	w10, [x10]
100029120:     	cmp	w10, #0xa
100029124:     	b.ne	0x100029140 <object::read::archive::parse_sysv_extended_name+0x104>
100029128:     	cbz	x9, 0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
10002912c:     	sub	x1, x9, #0x1
100029130:     	ldrb	w10, [x8, x1]
100029134:     	cmp	w10, #0x2f
100029138:     	csel	x0, x8, xzr, eq
10002913c:     	ret
100029140:     	mov	x0, x8
100029144:     	mov	x1, x9
100029148:     	ret
10002914c:     	add	x9, x2, x3
100029150:     	and	x10, x8, #0xf
100029154:     	mov	w13, #0x10              ; =16
100029158:     	sub	x13, x13, x10
10002915c:     	add	x10, x8, x13
100029160:     	cmp	x12, #0x20
100029164:     	b.lo	0x1000291b8 <object::read::archive::parse_sysv_extended_name+0x17c>
100029168:     	sub	x12, x3, #0x20
10002916c:     	add	x11, x13, x11
100029170:     	cmp	x11, x12
100029174:     	b.gt	0x1000291b8 <object::read::archive::parse_sysv_extended_name+0x17c>
100029178:     	sub	x11, x9, #0x20
10002917c:     	movi.16b	v0, #0xa
100029180:     	ldp	q1, q2, [x10]
100029184:     	cmeq.16b	v3, v1, v0
100029188:     	cmeq.16b	v4, v2, v0
10002918c:     	cmeq.16b	v1, v1, #0
100029190:     	cmeq.16b	v5, v2, #0
100029194:     	orr.16b	v2, v1, v3
100029198:     	orr.16b	v1, v5, v4
10002919c:     	orr.16b	v3, v1, v2
1000291a0:     	umaxp.16b	v3, v3, v3
1000291a4:     	fmov	x12, d3
1000291a8:     	cbnz	x12, 0x10002923c <object::read::archive::parse_sysv_extended_name+0x200>
1000291ac:     	add	x10, x10, #0x20
1000291b0:     	cmp	x10, x11
1000291b4:     	b.ls	0x100029180 <object::read::archive::parse_sysv_extended_name+0x144>
1000291b8:     	sub	x11, x9, #0x10
1000291bc:     	cmp	x10, x11
1000291c0:     	b.hi	0x1000291f4 <object::read::archive::parse_sysv_extended_name+0x1b8>
1000291c4:     	movi.16b	v0, #0xa
1000291c8:     	ldr	q1, [x10]
1000291cc:     	cmeq.16b	v2, v1, v0
1000291d0:     	cmeq.16b	v1, v1, #0
1000291d4:     	orr.16b	v1, v1, v2
1000291d8:     	shrn.8b	v1, v1, #0x4
1000291dc:     	fmov	x12, d1
1000291e0:     	ands	x12, x12, #0x8888888888888888
1000291e4:     	b.ne	0x100029254 <object::read::archive::parse_sysv_extended_name+0x218>
1000291e8:     	add	x10, x10, #0x10
1000291ec:     	cmp	x10, x11
1000291f0:     	b.ls	0x1000291c8 <object::read::archive::parse_sysv_extended_name+0x18c>
1000291f4:     	cmp	x10, x9
1000291f8:     	b.hs	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
1000291fc:     	ldr	q0, [x9, #-0x10]!
100029200:     	movi.16b	v1, #0xa
100029204:     	cmeq.16b	v1, v0, v1
100029208:     	cmeq.16b	v0, v0, #0
10002920c:     	orr.16b	v0, v0, v1
100029210:     	shrn.8b	v0, v0, #0x4
100029214:     	fmov	x10, d0
100029218:     	ands	x10, x10, #0x8888888888888888
10002921c:     	b.eq	0x100029230 <object::read::archive::parse_sysv_extended_name+0x1f4>
100029220:     	rbit	x10, x10
100029224:     	clz	x10, x10
100029228:     	add	x10, x9, x10, lsr #2
10002922c:     	b	0x100029118 <object::read::archive::parse_sysv_extended_name+0xdc>
100029230:     	mov	x0, #0x0                ; =0
100029234:     	mov	x1, x9
100029238:     	ret
10002923c:     	shrn.8b	v0, v2, #0x4
100029240:     	fmov	x9, d0
100029244:     	ands	x9, x9, #0x8888888888888888
100029248:     	b.eq	0x100029264 <object::read::archive::parse_sysv_extended_name+0x228>
10002924c:     	rbit	x9, x9
100029250:     	b	0x100029258 <object::read::archive::parse_sysv_extended_name+0x21c>
100029254:     	rbit	x9, x12
100029258:     	clz	x9, x9
10002925c:     	add	x10, x10, x9, lsr #2
100029260:     	b	0x100029118 <object::read::archive::parse_sysv_extended_name+0xdc>
100029264:     	shrn.8b	v0, v1, #0x4
100029268:     	fmov	x9, d0
10002926c:     	and	x9, x9, #0x8888888888888888
100029270:     	rbit	x9, x9
100029274:     	clz	x9, x9
100029278:     	add	x9, x10, x9, lsr #2
10002927c:     	add	x10, x9, #0x10
100029280:     	b	0x100029118 <object::read::archive::parse_sysv_extended_name+0xdc>
		...
