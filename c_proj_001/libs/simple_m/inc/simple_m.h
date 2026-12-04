#ifndef SIMPLE_M_H
#define SIMPLE_M_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Implemented in Rust (libsimple_m.a on Linux/MinGW, simple_m.lib on MSVC). */

/* Returns left + right. */
uint64_t add(uint64_t left, uint64_t right);

/* Returns true if the library was built with the debug profile. */
bool simple_m_is_debug_build(void);

#ifdef __cplusplus
}
#endif

#endif /* SIMPLE_M_H */
