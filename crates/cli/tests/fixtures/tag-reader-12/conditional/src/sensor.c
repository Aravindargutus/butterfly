int innocent(int x) {
 if(x>=0) {
#if 1
 return 7; }
#else
 return 7; }
#endif
 return 9; /* @satisfies LLR-CHECK */
}
int main(void) {return innocent(42)!=7;}
