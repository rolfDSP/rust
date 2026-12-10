cmake_minimum_required(VERSION 3.21)
project(c_proj_001 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# ---------------------------------------------------------------------------
# Build configurations: Debug and Release
# ---------------------------------------------------------------------------
get_property(IS_MULTI_CONFIG GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
if(IS_MULTI_CONFIG)
    # Visual Studio / Ninja Multi-Config: offer only Debug and Release
    set(CMAKE_CONFIGURATION_TYPES "Debug;Release" CACHE STRING "" FORCE)
elseif(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Release CACHE STRING "Debug or Release" FORCE)
endif()

# Folder name and Cargo profile of the active configuration
set(PROFILE_DIR "$<IF:$<CONFIG:Debug>,debug,release>")

# ---------------------------------------------------------------------------
# Target platform: architecture, OS and the matching Rust target triple
# ---------------------------------------------------------------------------
if(MSVC)
    set(_arch "${CMAKE_CXX_COMPILER_ARCHITECTURE_ID}")   # x64, ARM64
else()
    set(_arch "${CMAKE_SYSTEM_PROCESSOR}")              # x86_64, aarch64, AMD64
endif()
string(TOLOWER "${_arch}" _arch)
if(_arch MATCHES "^(x86_64|amd64|x64)$")
    set(TARGET_ARCH x86_64)
elseif(_arch MATCHES "^(aarch64|arm64)$")
    set(TARGET_ARCH aarch64)
else()
    message(FATAL_ERROR "Unsupported architecture: ${_arch}")
endif()

if(WIN32)
    set(TARGET_OS windows)
    if(MSVC)
        set(_rust_default ${TARGET_ARCH}-pc-windows-msvc)
    else()
        set(_rust_default ${TARGET_ARCH}-pc-windows-gnu)   # MinGW-w64
    endif()
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    set(TARGET_OS linux)
    set(_rust_default ${TARGET_ARCH}-unknown-linux-gnu)
else()
    message(FATAL_ERROR "Unsupported OS: ${CMAKE_SYSTEM_NAME}")
endif()
set(RUST_TARGET ${_rust_default} CACHE STRING "Rust target triple for the Rust libraries")

find_program(CARGO cargo HINTS "$ENV{HOME}/.cargo/bin" "$ENV{USERPROFILE}/.cargo/bin" REQUIRED)

message(STATUS "Target: ${TARGET_ARCH}/${TARGET_OS}, Rust target: ${RUST_TARGET}")

# The Rust std for MSVC uses the release C runtime (/MD). Use it for Debug
# too, so that C++ and Rust do not mix two different C runtimes.
set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)

# System libraries the Rust standard library needs
# (list them with: cargo rustc -- --print native-static-libs)
if(WIN32)
    set(RUST_SYSTEM_LIBS kernel32 ntdll userenv ws2_32 dbghelp)
else()
    find_package(Threads REQUIRED)
    set(RUST_SYSTEM_LIBS Threads::Threads ${CMAKE_DL_LIBS} m)
endif()

# ---------------------------------------------------------------------------
# add_rust_lib(<name>)
#   Builds libs/<name> with cargo (debug or release, matching the CMake
#   configuration), copies it to libs/<name>/lib/<arch>/<os>/<debug|release>/
#   and defines a CMake target <name> that C++ targets can link against.
# ---------------------------------------------------------------------------
function(add_rust_lib name)
    set(dir ${CMAKE_CURRENT_SOURCE_DIR}/libs/${name})
    if(RUST_TARGET MATCHES "msvc")
        set(file ${name}.lib)
    else()
        set(file lib${name}.a)
    endif()
    set(out_dir ${dir}/lib/${TARGET_ARCH}/${TARGET_OS})
    file(GLOB_RECURSE rs_sources CONFIGURE_DEPENDS ${dir}/src/*.rs)

    add_custom_command(
        OUTPUT  ${out_dir}/${PROFILE_DIR}/${file}
        COMMAND ${CARGO} build --profile $<IF:$<CONFIG:Debug>,dev,release>
                --target ${RUST_TARGET}
                --manifest-path ${dir}/Cargo.toml
                --target-dir ${dir}/target
        COMMAND ${CMAKE_COMMAND} -E make_directory ${out_dir}/${PROFILE_DIR}
        COMMAND ${CMAKE_COMMAND} -E copy
                ${dir}/target/${RUST_TARGET}/${PROFILE_DIR}/${file}
                ${out_dir}/${PROFILE_DIR}/${file}
        DEPENDS ${rs_sources} ${dir}/Cargo.toml
        COMMENT "Building Rust library ${name} (${RUST_TARGET})"
        VERBATIM
    )
    add_custom_target(${name}_build DEPENDS ${out_dir}/${PROFILE_DIR}/${file})

    add_library(${name} STATIC IMPORTED GLOBAL)
    set_target_properties(${name} PROPERTIES
        IMPORTED_CONFIGURATIONS "DEBUG;RELEASE"
        IMPORTED_LOCATION_DEBUG   ${out_dir}/debug/${file}
        IMPORTED_LOCATION_RELEASE ${out_dir}/release/${file}
        MAP_IMPORTED_CONFIG_RELWITHDEBINFO Release
        MAP_IMPORTED_CONFIG_MINSIZEREL     Release
        INTERFACE_INCLUDE_DIRECTORIES ${dir}/inc
    )
    add_dependencies(${name} ${name}_build)
    target_link_libraries(${name} INTERFACE ${RUST_SYSTEM_LIBS})
endfunction()

# --- Rust libraries ---------------------------------------------------------
add_rust_lib(simple_m)
add_rust_lib(not_so_simple)

# --- main program -----------------------------------------------------------
add_executable(c_proj_001 src/main.cpp)
target_link_libraries(c_proj_001 PRIVATE simple_m not_so_simple)

# MinGW: link the GCC/C++ runtime statically, so the .exe runs on any
# Windows 11 PC without extra DLLs.
if(MINGW)
    target_link_options(c_proj_001 PRIVATE -static)
endif()

# Place the executable in exe/<arch>/<os>/<debug|release>/
#   e.g. exe/x86_64/linux/release/c_proj_001
#        exe/x86_64/windows/debug/c_proj_001.exe
set_target_properties(c_proj_001 PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/exe/${TARGET_ARCH}/${TARGET_OS}/${PROFILE_DIR}
)
