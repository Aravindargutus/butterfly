/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* 3: one name in two files; a claim on guard.c::guard names neither */
#include "tags.h"

static int guard(void)
/* @satisfies LLR-GUARD */ { return 2; }

int right_entry(void) { return guard(); }
