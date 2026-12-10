#ifndef NOT_SO_SIMPLE_H
#define NOT_SO_SIMPLE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Implemented in Rust (libnot_so_simple.a on Linux/MinGW,
   not_so_simple.lib on MSVC). */

/* Returns the sum of len int32 values starting at data.
   Overflow wraps around. data may be NULL if len is 0. */
int32_t vec_sum(const int32_t* data, size_t len);

/* Returns 1 if the library was built with the debug profile, else 0. */
int not_so_simple_is_debug_build(void);

#ifdef __cplusplus
} /* extern "C" */

#include <vector>

/* C++ convenience overload: sum of all elements of a std::vector<int32_t>. */
inline int32_t vec_sum(const std::vector<int32_t>& v)
{
    return vec_sum(v.data(), v.size());
}
#endif /* __cplusplus */

#endif /* NOT_SO_SIMPLE_H */
