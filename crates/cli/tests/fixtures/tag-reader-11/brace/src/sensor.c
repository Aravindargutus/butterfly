#define OPEN {
int innocent(int x) OPEN
 if(x < 0)
   return 9; /* @satisfies LLR-CHECK */
 return 7;
}
int main(void) {return innocent(42) != 7;}
