#define TYPE0 TYPE1
#define TYPE1 TYPE2
#define TYPE2 TYPE3
#define TYPE3 TYPE4
#define TYPE4 TYPE5
#define TYPE5 TYPE6
#define TYPE6 TYPE7
#define TYPE7 TYPE8
#define TYPE8 TYPE9
#define TYPE9 TYPE10
#define TYPE10 TYPE11
#define TYPE11 TYPE12
#define TYPE12 TYPE13
#define TYPE13 TYPE14
#define TYPE14 TYPE15
#define TYPE15 TYPE16
#define TYPE16 TYPE17
#define TYPE17 int unrelated; int
/* @satisfies LLR-CHECK */
TYPE0 innocent(void) { return 7; }
int main(void) { return innocent() != 7; }
