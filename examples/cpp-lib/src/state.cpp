// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj
#include "flight/state.hpp"
#include "flight/util.hpp"

namespace flight {

FlightState g_state{};

void state_reset()  // @satisfies LLR-STATE-010
{
    g_state.altitude = 0;
    g_state.phase = 0;
    g_state.faults = 0;
}

void state_set_altitude(std::int32_t raw)  // @satisfies LLR-STATE-011
{
    const std::int32_t a = clamp_i32(raw, kAltMin, kAltMax);   // cross-module call
    if (a != raw) {
        state_raise_fault(kFaultAltClamped);
    }
    g_state.altitude = a;
}

std::int32_t state_altitude()  // @satisfies LLR-STATE-012
{ return g_state.altitude; }

void state_raise_fault(std::uint32_t bit)  // @satisfies LLR-STATE-013
{ g_state.faults |= bit; }

}  // namespace flight
