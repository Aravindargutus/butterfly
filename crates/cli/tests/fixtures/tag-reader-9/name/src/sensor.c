#include "decl_attr.h"
int /* @satisfies LLR-CHECK */ innocent(void) { return 7; }
#undef innocent
int main(void) {return innocent() != 7;}
