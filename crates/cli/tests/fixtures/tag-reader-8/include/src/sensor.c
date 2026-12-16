#define inline
#include "decl_attr.h"
int /* @satisfies LLR-CHECK */ inline innocent(void) {return 7;}
int main(void) { return innocent() != 7; }
