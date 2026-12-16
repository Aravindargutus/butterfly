<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<!-- Copyright (c) 2026 Dhakshnamoorthy Durgaraj -->

# c-tags — where a requirement tag is, and is not

A requirement tag is a claim that code implements a requirement, so reading
one wrongly is a false claim of implementation. `src/tags.c` and
`inc/arms.h` put tags where an audit of butterfly's reader, and its
re-reviews, found them read wrongly, each with what the reader must make of
it instead:

| case | where the tag is | what it is |
|---|---|---|
| two functions on one line | in the second's body | the second's, on its line; never the first's |
| a string, a macro's string | inside the quotes | no tag; a comment beside it is one |
| a splice in an ID | `LLR-SPL\` + newline + `IT` | no ID cut short: noted, credited nowhere |
| the opening line | after a statement and the `{` | its line's, not the whole function's |
| after a closing brace | `} /* tag */` | no earlier function's |
| `#if 0`, a dead `#ifdef` arm | in an arm the build compiled nothing from | kept as a note; credits nothing |
| `@verifies` | above a function | a verifies tag: it cites, and implements nothing |
| Allman, a two-line signature | above the declaration | the function's, as for `int f() {` |
| above a prototype | `/* tag */ int f(int);` then `int f(int x) {…}` | the prototype ends the search |
| in a prototype beside a definition | `int g(int /* tag */ v); int f(void) {…}` | the prototype's: a `;` ends a declaration |
| before a macro that may end a declaration | `int g(int /* tag */ v) END_DECL int f(void) {…}` | not `f`'s: nothing here expands a macro, and a group closed after a name ends another's declaration |
| in a macro's arguments above | `DECLARE(/* tag */ g)` then `int f(void) {…}` | not `f`'s, for the same reason |
| before a macro after a variable, or after an attribute | `int v /* tag */ END_DECL int f(void) {…}`, `int g(int /* tag */ a) __attribute__((unused)) END_DECL int f(void) {…}` | not `f`'s: a second type, or a second parameter list, follows the macro |
| after a prototype's `;`, the name below | `int g(void); /* tag */ int` then `f(void) {…}` | the definition's |
| in an arm of a shared header | `inc/arms.h`: in `#if ARMS_ON`, the function in `#else` or after `#endif` | kept as a note; credits nothing: the build may compile the function without it |
| in an arm of a shared body | `inc/arms.h`: `arm_body_on` / `arm_body_off`, and `arm_body_shared` in both units | the copy compiled with the arm only, by its own coverage records; the other's is a note |
| a comment in a directive | `# /* switch */ if 0`, `# /* e */ else` | white space: the same group and arms |
| byte-order mark, CRLF | on the 30th line above | found, at its own columns (the 31st is not) |
| `guard.c` twice | `left/guard.c`, `right/guard.c` | a claim on `guard.c::guard` names neither |

`build.sh` compiles it with clang's source-based coverage, runs the binary
once per test (as `../c-per-test` does), and builds it once more with
`LIMIT` defined, so one `#ifdef` is seen both compiled out and compiled in.
`inc/arms.h` is compiled by two units, `src/arms/on.c` with its arms and
`src/arms/off.c` without, so every arm shows compiled code.
The two generated files, with a byte-order mark and CRLF line ends, are
written by `build.sh` itself, where no checkout or editor can normalise them.

```sh
./build.sh
butterfly ingest build --source-root . --tests build/tests -o build/evidence.json
```

Tags that count for no function are listed by `ingest`, and kept in the
evidence as `tagNotes`, each with why. With an implements pattern that
takes a verifies tag's text (`patterns = ['@verifies\s+(LLR-[A-Z]+)']`),
`@verifies LLR-VERIFY` is still a verifies tag only, noted with both
patterns. `crates/cli/tests/tag_audit.rs` holds
ingest and `butterfly claims` to the table above.
