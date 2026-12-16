/* SPDX-License-Identifier: MIT OR Apache-2.0
 * Copyright (c) 2026 Dhakshnamoorthy Durgaraj */
#include "mode.h"
#include "state.h"

int mode_permits_engage(int gear_down, int speed_ok, int wow)
/* @satisfies LLR-MODE-020 */ {
    /* MC/DC decision with three conditions, in its own translation unit */
    if ((gear_down && speed_ok) || wow) {
        return 1;
    }
    return 0;
}

const char *mode_phase_name(uint8_t phase)
/* @satisfies LLR-MODE-021 */ {
    switch (phase) {
    case 0: return "TAXI";
    case 1: return "TAKEOFF";
    case 2: return "CLIMB";
    case 3: return "CRUISE";
    case 4: return "DESCENT";
    case 5: return "LANDING";
    default: return "UNKNOWN";
    }
}

void mode_advance(uint8_t phase)
/* @satisfies LLR-MODE-022 */ {
    g_state.phase = phase;   /* writes another module's global: data coupling */
}
