/* SPDX-License-Identifier: MIT OR Apache-2.0
 * Copyright (c) 2026 Dhakshnamoorthy Durgaraj */
#include "state.h"
#include "util.h"

/* the one definition; every other module reaches it through state.h */
flight_state_t g_state;

void state_reset(void)
/* @satisfies LLR-STATE-010 */ {
    g_state.altitude = 0;
    g_state.phase = 0;
    g_state.faults = 0;
}

void state_set_altitude(int32_t raw)
/* @satisfies LLR-STATE-011 */ {
    int32_t a = clamp_i32(raw, ALT_MIN, ALT_MAX);   /* cross-module call into util */
    if (a != raw) {
        state_raise_fault(FAULT_ALT_CLAMPED);
    }
    g_state.altitude = a;
}

int32_t state_altitude(void)
/* @satisfies LLR-STATE-012 */ {
    return g_state.altitude;
}

void state_raise_fault(uint32_t bit)
/* @satisfies LLR-STATE-013 */ {
    g_state.faults |= bit;
}
