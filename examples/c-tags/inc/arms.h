/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* Re-review of 9ebce70: one header, compiled by two units, one with
   ARMS_ON and one without, so every arm shows compiled code. A tag in an
   arm heads no function outside that arm: the build may compile the
   function without it, in the other arm or with the arm left out. */
#if ARMS_ON
static inline int arm_anchor(void) { return 1; }
/* @satisfies LLR-ARM-CROSS */
#else
static inline int arm_target(void) { return 7; }
#endif

#if ARMS_ON
static inline int arm_other(void) { return 2; }
/* @satisfies LLR-ARM-AFTER */
#endif
static inline int arm_shared(void) { return 8; }

#if ARMS_ON
/* @satisfies LLR-ARM-OWN */
static inline int arm_own(void) { return 3; }
#endif

/* Re-review of b32b892: one body under two headers, and a tag in an arm of
   it. on.c compiles arm_body_on, with the arm; off.c arm_body_off, without
   it. The tag is the first's only, as each one's own coverage records
   show: the file's lines, merged from both, may show neither. */
#if ARMS_ON
static inline int arm_body_on(int x) {
#else
static inline int arm_body_off(int x) {
#endif
#if ARMS_ON
    if (x == 0) {
        x += 2; /* @satisfies LLR-ARM-BODY */
    }
#else
    x += 4;
#endif
    return x;
}

/* And one function, compiled by both: the tag is the copy's compiled with
   the arm, and the copy's compiled without it is no implementation. */
static inline int arm_body_shared(int x) {
#if ARMS_ON
    x += 2; /* @satisfies LLR-ARM-SHARED */
#else
    x += 4;
#endif
    return x;
}
