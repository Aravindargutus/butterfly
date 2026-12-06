00000001000010a8 <d::main::{closure#0}>:
; d::main::{closure#0}():
; rmcdc/d.rs:9
1000010a8:     	sub	sp, sp, #0xa0
1000010ac:     	stp	x29, x30, [sp, #0x90]
1000010b0:     	add	x29, sp, #0x90
1000010b4:     	mov	x8, x0
1000010b8:     	mov	x0, x1
1000010bc:     	str	x0, [sp, #0x20]
1000010c0:     	str	x8, [sp, #0x40]
1000010c4:     	bl	0x1000028fc <<alloc::string::String as core::ops::deref::Deref>::deref>
1000010c8:     	str	x0, [sp, #0x28]
1000010cc:     	str	x1, [sp, #0x30]
; rmcdc/d.rs:9
1000010d0:     	b	0x100001104 <d::main::{closure#0}+0x5c>
1000010d4:     	ldr	x0, [sp, #0x20]
; rmcdc/d.rs:9
1000010d8:     	bl	0x100000d24 <core::ptr::drop_glue::<alloc::string::String>>
1000010dc:     	b	0x1000011d0 <d::main::{closure#0}+0x128>
1000010e0:     	mov	x8, x1
1000010e4:     	str	x0, [sp, #0x10]
1000010e8:     	str	w8, [sp, #0x1c]
1000010ec:     	b	0x1000010f0 <d::main::{closure#0}+0x48>
1000010f0:     	ldr	x9, [sp, #0x10]
1000010f4:     	ldr	w8, [sp, #0x1c]
1000010f8:     	str	x9, [sp, #0x48]
1000010fc:     	str	w8, [sp, #0x50]
100001100:     	b	0x1000010d4 <d::main::{closure#0}+0x2c>
100001104:     	ldr	x1, [sp, #0x30]
100001108:     	ldr	x0, [sp, #0x28]
; rmcdc/d.rs:9
10000110c:     	bl	0x100000888 <<str>::parse::<i32>>
100001110:     	str	x0, [sp, #0x8]
100001114:     	b	0x100001118 <d::main::{closure#0}+0x70>
100001118:     	ldr	x8, [sp, #0x8]
; rmcdc/d.rs:9
10000111c:     	stur	x8, [x29, #-0x38]
100001120:     	ldur	x8, [x29, #-0x38]
100001124:     	str	x8, [sp, #0x38]
100001128:     	ldr	x8, [sp, #0x38]
10000112c:     	stur	x8, [x29, #-0x30]
100001130:     	ldur	x8, [x29, #-0x30]
100001134:     	stur	x8, [x29, #-0x20]
100001138:     	ldur	x8, [x29, #-0x20]
10000113c:     	stur	x8, [x29, #-0x28]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/result.rs:1231
100001140:     	ldurb	w8, [x29, #-0x28]
100001144:     	tbz	w8, #0x0, 0x1000011a4 <d::main::{closure#0}+0xfc>
100001148:     	b	0x10000114c <d::main::{closure#0}+0xa4>
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/result.rs:1233
10000114c:     	ldurb	w8, [x29, #-0x27]
100001150:     	sub	x2, x29, #0x15
100001154:     	sturb	w8, [x29, #-0x15]
100001158:     	adrp	x0, 0x10003a000 <dyld_stub_binder+0x10003a000>
10000115c:     	add	x0, x0, #0xe70
100001160:     	mov	w8, #0x2b               ; =43
100001164:     	mov	x1, x8
100001168:     	adrp	x3, 0x100048000 <dyld_stub_binder+0x100048000>
10000116c:     	add	x3, x3, #0xb8
100001170:     	adrp	x4, 0x100048000 <dyld_stub_binder+0x100048000>
100001174:     	add	x4, x4, #0x58
100001178:     	bl	0x1000376f0 <core::result::unwrap_failed>
10000117c:     	b	0x1000011a0 <d::main::{closure#0}+0xf8>
100001180:     	stur	x0, [x29, #-0x10]
100001184:     	mov	x8, x1
100001188:     	stur	w8, [x29, #-0x8]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/result.rs:1227
10000118c:     	ldur	x9, [x29, #-0x10]
100001190:     	ldur	w8, [x29, #-0x8]
100001194:     	str	x9, [sp, #0x10]
100001198:     	str	w8, [sp, #0x1c]
10000119c:     	b	0x1000010f0 <d::main::{closure#0}+0x48>
1000011a0:     	brk	#0x1
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/result.rs:1232
1000011a4:     	ldur	w8, [x29, #-0x24]
1000011a8:     	str	w8, [sp, #0x4]
1000011ac:     	stur	w8, [x29, #-0x14]
; ~/.rustup/toolchains/1.97.1-aarch64-apple-darwin/lib/rustlib/src/rust/library/core/src/result.rs:1235
1000011b0:     	b	0x1000011b4 <d::main::{closure#0}+0x10c>
1000011b4:     	ldr	x0, [sp, #0x20]
; rmcdc/d.rs:9
1000011b8:     	bl	0x100000d24 <core::ptr::drop_glue::<alloc::string::String>>
1000011bc:     	ldr	w0, [sp, #0x4]
1000011c0:     	ldp	x29, x30, [sp, #0x90]
1000011c4:     	add	sp, sp, #0xa0
1000011c8:     	ret
1000011cc:     	bl	0x100037758 <core::panicking::panic_in_cleanup>
1000011d0:     	ldr	x0, [sp, #0x48]
1000011d4:     	bl	0x100037a98 <dyld_stub_binder+0x100037a98>

000000010000123c <d::main>:
; d::main():
; rmcdc/d.rs:9
10000123c:     	sub	sp, sp, #0x150
100001240:     	stp	x28, x27, [sp, #0x130]
100001244:     	stp	x29, x30, [sp, #0x140]
100001248:     	add	x29, sp, #0x140
10000124c:     	sub	x8, x29, #0x78
100001250:     	str	x8, [sp, #0x38]
100001254:     	bl	0x10001c874 <std::env::args>
100001258:     	ldr	x0, [sp, #0x38]
10000125c:     	add	x8, sp, #0xa0
100001260:     	str	x8, [sp, #0x40]
100001264:     	mov	w9, #0x1                ; =1
100001268:     	mov	x1, x9
10000126c:     	bl	0x100002a20 <<std::env::Args as core::iter::traits::iterator::Iterator>::skip>
100001270:     	ldr	x0, [sp, #0x40]
100001274:     	add	x8, sp, #0x78
100001278:     	str	x8, [sp, #0x48]
10000127c:     	bl	0x100000ee4 <<core::iter::adapters::skip::Skip<std::env::Args> as core::iter::traits::iterator::Iterator>::map::<i32, d::main::{closure#0}>>
100001280:     	ldr	x0, [sp, #0x48]
100001284:     	add	x8, sp, #0x60
100001288:     	str	x8, [sp, #0x50]
10000128c:     	bl	0x100000ed0 <<core::iter::adapters::map::Map<core::iter::adapters::skip::Skip<std::env::Args>, d::main::{closure#0}> as core::iter::traits::iterator::Iterator>::collect::<alloc::vec::Vec<i32>>>
100001290:     	ldr	x0, [sp, #0x50]
100001294:     	mov	x1, #0x0                ; =0
100001298:     	adrp	x2, 0x100048000 <dyld_stub_binder+0x100048000>
10000129c:     	add	x2, x2, #0x70
1000012a0:     	bl	0x100002764 <<alloc::vec::Vec<i32> as core::ops::index::Index<usize>>::index>
1000012a4:     	str	x0, [sp, #0x58]
1000012a8:     	b	0x1000012c8 <d::main+0x8c>
1000012ac:     	add	x0, sp, #0x60
1000012b0:     	bl	0x100000b84 <core::ptr::drop_glue::<alloc::vec::Vec<i32>>>
1000012b4:     	b	0x1000013ac <d::main+0x170>
1000012b8:     	stur	x0, [x29, #-0x28]
1000012bc:     	mov	x8, x1
1000012c0:     	stur	w8, [x29, #-0x20]
1000012c4:     	b	0x1000012ac <d::main+0x70>
1000012c8:     	ldr	x8, [sp, #0x58]
; rmcdc/d.rs:9
1000012cc:     	ldr	w8, [x8]
1000012d0:     	str	w8, [sp, #0x2c]
1000012d4:     	add	x0, sp, #0x60
1000012d8:     	mov	w8, #0x1                ; =1
1000012dc:     	mov	x1, x8
1000012e0:     	adrp	x2, 0x100048000 <dyld_stub_binder+0x100048000>
1000012e4:     	add	x2, x2, #0x88
1000012e8:     	bl	0x100002764 <<alloc::vec::Vec<i32> as core::ops::index::Index<usize>>::index>
1000012ec:     	str	x0, [sp, #0x30]
1000012f0:     	b	0x1000012f4 <d::main+0xb8>
1000012f4:     	ldr	x8, [sp, #0x30]
; rmcdc/d.rs:9
1000012f8:     	ldr	w8, [x8]
1000012fc:     	str	w8, [sp, #0x1c]
100001300:     	add	x0, sp, #0x60
100001304:     	mov	w8, #0x2                ; =2
100001308:     	mov	x1, x8
10000130c:     	adrp	x2, 0x100048000 <dyld_stub_binder+0x100048000>
100001310:     	add	x2, x2, #0xa0
100001314:     	bl	0x100002764 <<alloc::vec::Vec<i32> as core::ops::index::Index<usize>>::index>
100001318:     	str	x0, [sp, #0x20]
10000131c:     	b	0x100001320 <d::main+0xe4>
100001320:     	ldr	w1, [sp, #0x1c]
100001324:     	ldr	w0, [sp, #0x2c]
100001328:     	ldr	x8, [sp, #0x20]
; rmcdc/d.rs:9
10000132c:     	ldr	w2, [x8]
100001330:     	bl	0x100002ab8 <_decide>
100001334:     	str	w0, [sp, #0x18]
100001338:     	b	0x10000133c <d::main+0x100>
10000133c:     	ldr	w8, [sp, #0x18]
100001340:     	sub	x0, x29, #0x51
; rmcdc/d.rs:9
100001344:     	sturb	w8, [x29, #-0x51]
100001348:     	mov	x8, x0
10000134c:     	stur	x8, [x29, #-0x18]
100001350:     	sub	x8, x29, #0x38
100001354:     	bl	0x1000008c0 <<core::fmt::rt::Argument>::new_display::<bool>>
100001358:     	b	0x10000135c <d::main+0x120>
10000135c:     	ldur	q0, [x29, #-0x38]
100001360:     	sub	x1, x29, #0x50
100001364:     	stur	q0, [x29, #-0x50]
100001368:     	adrp	x0, 0x100039000 <GCC_except_table693+0x10>
10000136c:     	add	x0, x0, #0x429
100001370:     	bl	0x1000008ec <<core::fmt::Arguments>::new::<4, 1>>
100001374:     	str	x0, [sp, #0x8]
100001378:     	str	x1, [sp, #0x10]
10000137c:     	b	0x100001380 <d::main+0x144>
100001380:     	ldr	x1, [sp, #0x10]
100001384:     	ldr	x0, [sp, #0x8]
; rmcdc/d.rs:9
100001388:     	bl	0x10001d56c <std::io::stdio::_print>
10000138c:     	b	0x100001390 <d::main+0x154>
100001390:     	add	x0, sp, #0x60
100001394:     	bl	0x100000b84 <core::ptr::drop_glue::<alloc::vec::Vec<i32>>>
100001398:     	ldp	x29, x30, [sp, #0x140]
10000139c:     	ldp	x28, x27, [sp, #0x130]
1000013a0:     	add	sp, sp, #0x150
1000013a4:     	ret
1000013a8:     	bl	0x100037758 <core::panicking::panic_in_cleanup>
1000013ac:     	ldur	x0, [x29, #-0x28]
1000013b0:     	bl	0x100037a98 <dyld_stub_binder+0x100037a98>

0000000100002ab8 <_decide>:
; decide():
; rmcdc/d.rs:3
100002ab8:     	sub	sp, sp, #0x20
100002abc:     	str	w1, [sp, #0x8]
100002ac0:     	str	w2, [sp, #0xc]
100002ac4:     	str	w0, [sp, #0x14]
100002ac8:     	str	w1, [sp, #0x18]
100002acc:     	str	w2, [sp, #0x1c]
; rmcdc/d.rs:4
100002ad0:     	subs	w8, w0, #0x0
100002ad4:     	b.gt	0x100002aec <_decide+0x34>
100002ad8:     	b	0x100002adc <_decide+0x24>
100002adc:     	ldr	w8, [sp, #0xc]
; rmcdc/d.rs:4
100002ae0:     	subs	w8, w8, #0x3
100002ae4:     	b.eq	0x100002afc <_decide+0x44>
100002ae8:     	b	0x100002b08 <_decide+0x50>
100002aec:     	ldr	w8, [sp, #0x8]
; rmcdc/d.rs:4
100002af0:     	subs	w8, w8, #0xa
100002af4:     	b.ge	0x100002adc <_decide+0x24>
100002af8:     	b	0x100002afc <_decide+0x44>
; rmcdc/d.rs:5
100002afc:     	mov	w8, #0x1                ; =1
100002b00:     	strb	w8, [sp, #0x13]
; rmcdc/d.rs:8
100002b04:     	b	0x100002b10 <_decide+0x58>
; rmcdc/d.rs:7
100002b08:     	strb	wzr, [sp, #0x13]
; rmcdc/d.rs:8
100002b0c:     	b	0x100002b10 <_decide+0x58>
100002b10:     	ldrb	w8, [sp, #0x13]
100002b14:     	and	w0, w8, #0x1
100002b18:     	add	sp, sp, #0x20
100002b1c:     	ret
