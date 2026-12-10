#include <cstdint>
#include <iostream>

#include "simple_m.h"  // C API of the Rust library simple_m
#include "not_so_simple.h"
#include "../libs/not_so_simple/inc/not_so_simple.h"

#if defined(_WIN32)
constexpr const char* kPlatform = "Windows";
#elif defined(__linux__)
constexpr const char* kPlatform = "Linux";
#else
constexpr const char* kPlatform = "unknown";
#endif

#ifdef NDEBUG
constexpr const char* kBuild = "Release";
#else
constexpr const char* kBuild = "Debug";
#endif

int main() {
    std::cout << "Platform: " << kPlatform << '\n'
              << "C++ program build: " << kBuild << '\n'
              << "Rust library build: "
              << (simple_m_is_debug_build() ? "Debug" : "Release") << "\n\n";

    const std::uint64_t pairs[][2] = {{2, 2}, {40, 2}, {1000000, 234567}};

    std::cout << "Demo: calling Rust function add() from C++\n";
    for (const auto& p : pairs) {
        std::cout << "  add(" << p[0] << ", " << p[1] << ") = "
                  << add(p[0], p[1]) << '\n';
    }

    std::vector<int32_t> v{1, 2, 3, 4, 5, 6};
    std::cout << "Demo: calling Rust function vec_sum from not_so_simple yields: " << vec_sum(v) << std::endl;
    return 0;
}
