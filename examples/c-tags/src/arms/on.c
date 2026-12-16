/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* Re-review of 9ebce70: inc/arms.h with its arms in */
#define ARMS_ON 1
#include "arms.h"

int arms_on_entry(void);
int arms_on_entry(void) { return arm_anchor() + arm_other() + arm_shared() + arm_own() + arm_body_on(0) + arm_body_shared(0); }
