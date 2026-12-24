#include <stdint.h>

enum { SAFE = 0, ACTIVE = 1 };

static int32_t enter_safe_state(void) {
    return SAFE;
}

int32_t process_reading(int32_t value) {
    if (value < 0) {
        return enter_safe_state();  /* @satisfies LLR-SENSOR-01 */
    }
    return ACTIVE;  /* @satisfies LLR-SENSOR-02 */
}