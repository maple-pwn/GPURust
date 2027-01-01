#include <stdint.h>
#include <stdio.h>

extern int32_t compute(void);

int main(void) {
    int32_t result = compute();
    printf("%d\n", (int)result);
    return result == 42 ? 0 : 1;
}
