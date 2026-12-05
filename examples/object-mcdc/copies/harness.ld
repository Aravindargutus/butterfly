/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */
/* The test harness of image H: loaded above the flight image, which it
   calls and does not touch. */
ENTRY(_start)
SECTIONS
{
  . = 0x40100000;
  .text   : { KEEP(*(.text._start)) *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data   : { *(.data .data.*) }
  .bss    : { *(.bss .bss.*) *(COMMON) }
  . = ALIGN(16);
  . += 0x10000;
  __stack_top = .;
  /DISCARD/ : { *(.comment) *(.ARM.exidx*) }
}
