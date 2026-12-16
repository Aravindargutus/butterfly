#define API
#include "decl_attr.h"
int /* @satisfies LLR-CHECK */ API innocent(void) { return 7; }
int main(void) { return innocent() != 7; }
