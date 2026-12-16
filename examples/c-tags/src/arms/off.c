/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* Re-review of 9ebce70: inc/arms.h with its arms left out */
#define ARMS_ON 0
#include "arms.h"

int arms_off_entry(void);
int arms_off_entry(void) { return arm_target() + arm_shared() + arm_body_off(0) + arm_body_shared(0); }
