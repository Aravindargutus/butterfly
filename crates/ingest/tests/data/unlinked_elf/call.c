// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj
int g(int);
int a(int x) {
  int y = g(x);
  if (y > 2) {
    y = y * 7;
    return y;
  }
  return 0;
}
