#include <stdint.h>
#include <string.h>
int32_t process_reading(int32_t value);
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    if (strcmp(argv[1], "nominal") == 0) return process_reading(42) == 1 ? 0 : 1;
    if (strcmp(argv[1], "fault") == 0) return process_reading(-1) == 0 ? 0 : 1;
    return 2;
}
