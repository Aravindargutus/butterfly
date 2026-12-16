#define DECL(...) int unrelated; int innocent(void)
DECL( /* @satisfies LLR-CHECK */ whatever ) { return 7; }
int main(void) {return innocent() != 7;}
