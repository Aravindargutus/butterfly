static inline int unrelated(void) { return 123; /* @satisfies LLR-CHECK */ } int innocent(void) { return 7; }
int main(void) {return innocent() != 7;}
