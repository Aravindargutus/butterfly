#define DECL(...) int unrelated; int innocent(void)
#define CAT(a,b) a##b
CAT(DE,CL)(/* @satisfies LLR-CHECK */ whatever) { return 7; }
int main(void) {return innocent() != 7;}
