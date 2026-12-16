/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* One binary, run once per test (as examples/c-per-test), so the evidence
   names what each test ran. */

#include <stdio.h>
#include <string.h>
#include "tags.h"

int proto(int x);

/* enters called, never never_called, though they share a line */
static int t_called(void) { return called(1) != 2; }

static int t_decoy(void) { return decoy()[0] != '/'; }

/* the normal path through sensor: its opening line runs, as every call's */
static int t_sensor_normal(void) { return sensor(3) != 3; }

static int t_all(void) {
    int bad = 0;
    bad |= never_called(1) != 0;
    bad |= macro_user()[0] != '/';
    bad |= spliced() != 7;
    bad |= sensor(-1) != -1;
    bad |= before() + after() != 3;
    bad |= innocent() != 3;
    bad |= active_arm() != 4;
    bad |= live_arm() != 5;
    bad |= step(20) < 9;
    bad |= checker() != 6;
    bad |= allman(2) != 4;
    bad |= multi(1, 2) != 3;
    bad |= proto(5) != 5;
    bad |= left_entry() + right_entry() != 3;
    bad |= bom_fn() != 9;
    bad |= far_fn() != 10;
    return bad;
}

int main(int argc, char **argv) {
    static const struct { const char *name; int (*run)(void); } tests[] = {
        { "t_called", t_called },
        { "t_decoy", t_decoy },
        { "t_sensor_normal", t_sensor_normal },
        { "t_all", t_all },
    };
    for (size_t i = 0; argc > 1 && i < sizeof tests / sizeof tests[0]; i++)
        if (strcmp(argv[1], tests[i].name) == 0) return tests[i].run();
    fprintf(stderr, "usage: tests-instr <test>\n");
    return 2;
}
