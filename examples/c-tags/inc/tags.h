/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */
#ifndef TAGS_H
#define TAGS_H
int called(int x);
int never_called(int x);
const char *decoy(void);
const char *macro_user(void);
int spliced(void);
int sensor(int x);
int before(void);
int after(void);
int innocent(void);
int active_arm(void);
int live_arm(void);
int step(int x);
int checker(void);
int allman(int x);
int multi(int a, int b);
int left_entry(void);
int right_entry(void);
int bom_fn(void);
int far_fn(void);
int beside(void);
int beside_split(void);
int own_param(int v);
int after_macro_end(void);
int after_macro_decl(void);
int after_proto(void);
int after_macro_var(void);
int after_macro_attr(void);
int after_macro_type(void);
int after_dead(void);
int else_live(void);
#endif
