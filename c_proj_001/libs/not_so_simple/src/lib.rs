//! not_so_simple: a Rust static library with a C ABI for use from C/C++.
//!
//! The C++ overload `vec_sum(const std::vector<int32_t>&)` lives in
//! inc/not_so_simple.h and forwards to the C function below.

use core::ffi::c_int;

/// Returns the sum of `len` 32-bit signed integers starting at `data`.
///
/// Overflow wraps around (two's complement), so the function never panics.
/// A null `data` or `len == 0` returns 0.
///
/// # Safety
/// `data` must point to at least `len` readable, initialized `i32` values
/// (or be null when `len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vec_sum(data: *const i32, len: usize) -> i32 {
    if data.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: the caller guarantees `data` points to `len` valid i32 values.
    let values = unsafe { core::slice::from_raw_parts(data, len) };
    values.iter().fold(0i32, |acc, &x| acc.wrapping_add(x))
}

/// Returns 1 if this library was built with the debug profile, 0 otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn not_so_simple_is_debug_build() -> c_int {
    cfg!(debug_assertions) as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(v: &[i32]) -> i32 {
        unsafe { vec_sum(v.as_ptr(), v.len()) }
    }

    #[test]
    fn sums_elements() {
        assert_eq!(sum(&[1, 2, 3, -4]), 2);
    }

    #[test]
    fn empty_and_null() {
        assert_eq!(sum(&[]), 0);
        assert_eq!(unsafe { vec_sum(core::ptr::null(), 5) }, 0);
    }

    #[test]
    fn wraps_on_overflow() {
        assert_eq!(sum(&[i32::MAX, 1]), i32::MIN);
    }
}
