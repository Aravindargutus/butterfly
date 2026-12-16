#define unsignedlong int unrelated; int
#define SPEC unsigned ??=??= long
/* @satisfies LLR-CHECK */
SPEC innocent(void) { return 7; }
int main(void) {return innocent() != 7;}
