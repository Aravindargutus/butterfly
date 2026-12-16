/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */

/* Requirement tags placed where the tag audit found them read wrongly.
   Each case says what the reader must make of it, and
   crates/cli/tests/tag_audit.rs holds ingest and `butterfly claims` to it,
   on the coverage this file really compiles to. The numbers are the
   audit's findings. */

/* Check the prototypes at the end so this fixture has no unknown header macros. */

/* 1, 5: two functions on one line. The tag in the second's body is the
   second's alone, and claims its line, which a call of the first also
   runs. */
int called(int x) { return x + 1; } int never_called(int x) { return x - 1; /* @satisfies LLR-NEVER */ }

/* 4: a tag in a string is no tag; the comment beside it is one */
const char *decoy(void) {
    return "// @satisfies LLR-STRING"; /* @satisfies LLR-REAL */
}

#define MESSAGE "/* @satisfies LLR-MACROSTRING */"
const char *macro_user(void) { return MESSAGE; }

/* 4: a splice inside an ID gives no ID cut short */
int spliced(void) {
    return 7; /* @satisfies LLR-SPL\
IT */
}

/* 5: a statement, then the tag, on the opening line: the tag claims that
   line, not the function */
int sensor(int x) { if (x < 0) return -1; /* @satisfies LLR-OPEN */
    return x;
}

/* 5: a tag after a closing brace is no earlier function's */
int before(void) { return 1; } /* @satisfies LLR-AFTER */
int after(void) { return 2; }

/* 6: compiled out, so never a live function's: the tag is kept, said,
   and credits nothing */
#if 0
/* @satisfies LLR-DEAD */
#endif
int innocent(void) { return 3; }

#ifdef TAGS_NEVER_DEFINED
/* @satisfies LLR-ELSE-DEAD */
#else
int active_arm(void) { return 4; }
#endif

#ifndef TAGS_NEVER_DEFINED
/* @satisfies LLR-LIVE */
int live_arm(void) { return 5; }
#endif

int step(int x) {
#ifdef LIMIT
    x = x > 9 ? 9 : x; /* @satisfies LLR-LIMIT */
#endif
    return x;
}

/* 7: a verifies tag cites the requirement; it implements nothing */
/* @verifies LLR-VERIFY */
int checker(void) { return 6; }

/* 8: an Allman brace, and a signature over two lines, are headed alike */
/* @satisfies LLR-ALLMAN */
int allman(int x)
{
    return x * 2;
}

/* @satisfies LLR-MULTI */
int multi(int a,
          int b)
{
    return a + b;
}

/* 8: a prototype ends the search for the definition's header */
/* @satisfies LLR-PROTO */
int proto(int x);
int proto(int x) { return x; }

/* Re-review 5: a declaration ends at its `;`. A tag in a prototype written
   beside a definition is the prototype's, on one line or over two; a tag in
   the definition's own parameters is the definition's. */
int declared_only(int /* @satisfies LLR-PROTO-SAME */ value); int beside(void) { return 8; }
int declared_split(int /* @satisfies LLR-PROTO-SPLIT */
                   value); int beside_split(void) { return 9; }
int declared_three(int value); int own_param(int /* @satisfies LLR-OWN-PARAM */ v) { return v; }

/* Re-review of 9ebce70: a macro may end a declaration, and one that
   declares takes its arguments with it. Nothing here expands a macro, so a
   tag in either is not the definition's. A tag after a prototype's `;` is
   the definition's, though its name is on the next line. */
#define END_DECL ;
#define DECLARE(fn) int fn(void);
int macro_ended(int /* @satisfies LLR-MACRO-END */ v) END_DECL int after_macro_end(void) { return 12; }
DECLARE(/* @satisfies LLR-MACRO-DECL */ macro_declared)
int after_macro_decl(void) { return 13; }
int declared_four(void); /* @satisfies LLR-AFTER-PROTO */ int
after_proto(void) { return 14; }

/* Re-review of b32b892: the macro ends a variable's declaration, and a
   prototype's after its attribute. What follows each is a second
   declaration, so the tag before the macro is no definition's. */
int unrelated_var /* @satisfies LLR-MACRO-VAR */ END_DECL int after_macro_var(void) { return 15; }
int unrelated_fn(int /* @satisfies LLR-MACRO-ATTR */ arg) __attribute__((unused)) END_DECL int after_macro_attr(void) { return 16; }

/* Re-review of 6d2f071: a macro that ends the variable and takes the
   function's type with it. Two names stand before the function's own: the
   variable's and the macro, more than one declaration's specifiers are read
   to hold after a type keyword, so the tag before them is no definition's. */
#define NEXT_FN ; int
int unrelated_type /* @satisfies LLR-MACRO-TYPE */ NEXT_FN after_macro_type(void) { return 17; }

/* Re-review 6: a comment is white space between a directive's tokens, so
   this group is `#if 0`, and this `#ifdef` and `#else` are its arms */
# /* switch */ if 0
/* @satisfies LLR-DEAD-COMMENT */
# /* end */ endif
int after_dead(void) { return 10; }

/* c */ # /* d */ ifdef TAGS_NEVER_DEFINED
/* @satisfies LLR-ELSE-COMMENT */
# /* e */ else /* f */
/* @satisfies LLR-ELSE-LIVE */
int else_live(void) { return 11; }
#endif

#include "tags.h"
