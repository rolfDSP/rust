# c_proj_001 — Calling Rust from C++ (Linux and Windows 11, Debug and Release)

This example shows a C++ program that calls functions from a library written in Rust.
The Rust code is compiled into a C-compatible **static library**. A C header
describes the library's functions, and CMake links it into the C++ executable.

The same sources build for:

| Platform   | How                                                  | Debug | Release |
|------------|------------------------------------------------------|:-----:|:-------:|
| Linux      | GCC/Clang on Linux or WSL                            |  ✔    |   ✔     |
| Windows 11 | **Cross-compiled** on Linux/WSL with MinGW-w64       |  ✔    |   ✔     |
| Windows 11 | **Natively** on Windows with Visual Studio (MSVC)    |  ✔    |   ✔     |

```
┌────────────────────┐   #include "simple_m.h"   ┌──────────────────────────┐
│  src/main.cpp      │ ────────────────────────▶ │ libs/simple_m/inc/*.h    │
│  (C++)             │                           │ (C declarations)         │
└─────────┬──────────┘                           └──────────────────────────┘
          │ linked with
          ▼
┌────────────────────────────────────────────┐ built from ┌────────────────────┐
│ libs/simple_m/lib/<arch>/<os>/<profile>/   │ ◀───────── │ libs/simple_m/src/ │
│   libsimple_m.a  (Linux, MinGW)            │   cargo    │ lib.rs (Rust)      │
│   simple_m.lib   (MSVC)                    │            │                    │
└────────────────────────────────────────────┘            └────────────────────┘
```

---

## 1. Project layout

```
c_proj_001/
├── CMakeLists.txt                 # Builds the Rust libs (via cargo) and the C++ program
├── CMakePresets.json              # Ready-made configurations: Linux / Windows, Debug / Release
├── cmake/
│   └── toolchain-mingw-w64-x86_64.cmake   # Cross-compiler settings for Windows builds on Linux
├── src/
│   └── main.cpp                   # The C++ demo program
├── libs/
│   └── simple_m/                  # A Rust library with a C interface
│       ├── Cargo.toml             # Rust package; crate-type = staticlib
│       ├── Makefile               # Optional: build the library without CMake
│       ├── src/lib.rs             # Rust implementation (extern "C" functions)
│       ├── inc/simple_m.h         # C/C++ header that declares those functions
│       ├── target/                # Cargo's build folder (generated)
│       └── lib/<arch>/<os>/<profile>/   # Built library (generated)
├── build/<preset>/                # CMake build files, one folder per preset (generated)
└── exe/<arch>/<os>/<profile>/     # The finished executables (generated)
```

* `<arch>` is the CPU architecture: `x86_64` or `aarch64`.
* `<os>` is `linux` or `windows`.
* `<profile>` is `debug` or `release`.

So all variants can exist side by side, for example:

```
exe/x86_64/linux/debug/c_proj_001
exe/x86_64/linux/release/c_proj_001
exe/x86_64/windows/debug/c_proj_001.exe
exe/x86_64/windows/release/c_proj_001.exe
```

> The MinGW and the MSVC build both write `exe/x86_64/windows/<profile>/c_proj_001.exe`.
> Whichever you build last replaces the other. Their libraries do not clash
> (`libsimple_m.a` vs. `simple_m.lib`).

## 2. Prerequisites

### Linux / WSL (Linux builds and Windows cross builds)

| Tool         | Purpose                           | Install / check                               |
|--------------|-----------------------------------|-----------------------------------------------|
| Rust/Cargo   | Compiles the Rust library         | <https://rustup.rs>, `cargo --version`        |
| CMake ≥ 3.21 | Configures and builds the project | `sudo apt install cmake`                      |
| g++          | C++ compiler for Linux            | `sudo apt install build-essential`            |
| MinGW-w64    | C++ cross-compiler for Windows    | `sudo apt install g++-mingw-w64-x86-64`       |
| Rust target  | Rust std for Windows (GNU ABI)    | `rustup target add x86_64-pc-windows-gnu`     |

MinGW-w64 and the Windows Rust target are only needed for Windows cross builds.

### Windows 11 (native builds)

| Tool                | Purpose                                     | Notes |
|---------------------|---------------------------------------------|-------|
| Visual Studio 2022 or newer (Community or Build Tools) | MSVC C++ compiler | Workload **"Desktop development with C++"**. It includes CMake. |
| Rust/Cargo          | Compiles the Rust library                   | <https://rustup.rs>. The default host is `x86_64-pc-windows-msvc`. |

`make` is **not** needed. CMake calls `cargo` directly.

## 3. Build and run

All builds use the presets in `CMakePresets.json`. List them with
`cmake --list-presets`. Each preset only shows up on the system it works on.

| Configure preset        | Build preset(s)                                   | Runs on  | Produces |
|-------------------------|---------------------------------------------------|----------|----------|
| `linux-debug`           | `linux-debug`                                     | Linux    | `exe/x86_64/linux/debug/c_proj_001` |
| `linux-release`         | `linux-release`                                   | Linux    | `exe/x86_64/linux/release/c_proj_001` |
| `windows-mingw-debug`   | `windows-mingw-debug`                             | Linux    | `exe/x86_64/windows/debug/c_proj_001.exe` |
| `windows-mingw-release` | `windows-mingw-release`                           | Linux    | `exe/x86_64/windows/release/c_proj_001.exe` |
| `windows-msvc`          | `windows-msvc-debug`, `windows-msvc-release`      | Windows  | `exe\x86_64\windows\{debug,release}\c_proj_001.exe` |

### 3.1 Linux

```bash
cmake --preset linux-debug   && cmake --build --preset linux-debug
cmake --preset linux-release && cmake --build --preset linux-release

./exe/x86_64/linux/debug/c_proj_001
./exe/x86_64/linux/release/c_proj_001
```

### 3.2 Windows 11 — cross-compiled on Linux / WSL

```bash
cmake --preset windows-mingw-debug   && cmake --build --preset windows-mingw-debug
cmake --preset windows-mingw-release && cmake --build --preset windows-mingw-release
```

Copy `exe/x86_64/windows/<profile>/c_proj_001.exe` to any Windows 11 PC and run it.
It is linked statically (`-static`) and only needs DLLs that ship with Windows
(`KERNEL32.dll`, `msvcrt.dll`).

In **WSL** you can start it straight from the Linux shell:

```bash
./exe/x86_64/windows/release/c_proj_001.exe
```

### 3.3 Windows 11 — native with Visual Studio

Open a **"Developer PowerShell for VS"** (or any terminal where `cmake` is on the
`PATH`) in the project folder:

```powershell
cmake --preset windows-msvc                      # configure once (Debug + Release)
cmake --build --preset windows-msvc-debug
cmake --build --preset windows-msvc-release

.\exe\x86_64\windows\debug\c_proj_001.exe
.\exe\x86_64\windows\release\c_proj_001.exe
```

Alternatively, open the folder in Visual Studio (**File → Open → Folder**). It
reads `CMakePresets.json`, and you choose the preset and Debug/Release in the
toolbar.

> Keep the project on a Windows drive (e.g. `C:\dev\c_proj_001`) for native builds.
> Visual Studio does not work well with `\\wsl.localhost\...` paths. It also warns
> if the build folder is inside `%TEMP%`.

### 3.4 Expected output

```
Platform: Windows
C++ program build: Debug
Rust library build: Debug

Demo: calling Rust function add() from C++
  add(2, 2) = 4
  add(40, 2) = 42
  add(1000000, 234567) = 1234567
```

The first three lines show the platform and confirm that the C++ program and the
Rust library were both built with the same profile.

### 3.5 Without presets

Presets are a shortcut. The classic commands still work (default: Release):

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Debug     # or Release
cmake --build build

# Windows cross build
cmake -S . -B build-win -DCMAKE_BUILD_TYPE=Release \
      -DCMAKE_TOOLCHAIN_FILE=cmake/toolchain-mingw-w64-x86_64.cmake
cmake --build build-win
```

```powershell
# Visual Studio (multi-config): choose the configuration at build time
cmake -S . -B build
cmake --build build --config Debug
cmake --build build --config Release
```

### 3.6 Cleaning up

```bash
rm -rf build exe libs/simple_m/lib
cargo clean --manifest-path libs/simple_m/Cargo.toml
```

## 4. How it works

### 4.1 The Rust side — `libs/simple_m/src/lib.rs`

```rust
#[unsafe(no_mangle)]
pub extern "C" fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[unsafe(no_mangle)]
pub extern "C" fn simple_m_is_debug_build() -> bool {
    cfg!(debug_assertions)          // true in the dev (debug) profile
}
```

* `extern "C"` uses the **C calling convention**, so C and C++ code can call the
  function.
* `#[unsafe(no_mangle)]` keeps the symbol name exactly `add`. Without it, Rust
  "mangles" the name and the linker cannot find it. (`unsafe(...)` is the
  required spelling in Rust edition 2024.)
* `pub` exports the function from the crate.

### 4.2 The crate type — `libs/simple_m/Cargo.toml`

```toml
[lib]
crate-type = ["staticlib", "rlib"]
```

* `staticlib` produces a static library that C/C++ linkers understand. It bundles
  the Rust standard library inside it. The file name depends on the target:
  `libsimple_m.a` for Linux and MinGW, `simple_m.lib` for MSVC.
* `rlib` is the normal Rust library format. It is kept so that `cargo test` and
  other Rust crates can still use the library.

### 4.3 The C header — `libs/simple_m/inc/simple_m.h`

```c
#include <stdbool.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
uint64_t add(uint64_t left, uint64_t right);
bool     simple_m_is_debug_build(void);
#ifdef __cplusplus
}
#endif
```

The header is the **contract** between both languages. The compiler does not check
it against the Rust code, so you must keep it in sync by hand. The
`extern "C"` block stops C++ from mangling the names, so they match the Rust symbols.

### 4.4 Debug and Release

The CMake configuration chooses the profile for **both** languages:

| CMake configuration | C++ compiler flags        | Cargo profile         | Folder name |
|---------------------|---------------------------|-----------------------|-------------|
| `Debug`             | no optimisation, debug info, `NDEBUG` not set | `dev` (`cargo build`) | `debug` |
| `Release`           | optimised, `NDEBUG` set   | `release` (`cargo build --release`) | `release` |

* **Single-config generators** (Makefiles, Ninja): the configuration is fixed when
  you configure, via `CMAKE_BUILD_TYPE` or the preset. That is why there are
  separate `-debug` and `-release` presets.
* **Multi-config generators** (Visual Studio): one configure step, and you choose
  `--config Debug` or `--config Release` when building. CMake only offers these
  two configurations.

### 4.5 Windows specifics

| Topic | MinGW-w64 (cross build) | MSVC (native) |
|-------|-------------------------|---------------|
| Rust target | `x86_64-pc-windows-gnu` | `x86_64-pc-windows-msvc` |
| Library file | `libsimple_m.a` | `simple_m.lib` |
| System libraries for Rust std | `kernel32 ntdll userenv ws2_32 dbghelp` | same |
| C runtime | MinGW runtime, linked statically (`-static`) | `/MD` (DLL runtime) for **Debug and Release** |

**Why `/MD` in Debug, too?** The Rust standard library for MSVC is always built
against the release C runtime (`msvcrt`). MSVC's default for Debug is the debug
runtime (`/MDd`). Mixing the two in one program can cause linker warnings and
subtle memory bugs. So `CMakeLists.txt` sets
`CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL` for all configurations. Debug
builds still have no optimisation and full debug info. They only skip the
debug-heap checks of the C runtime.

The list of system libraries comes from Rust itself. To see it for any target:

```bash
cd libs/simple_m
cargo rustc --release --target <triple> --crate-type staticlib -- --print native-static-libs
```

### 4.6 CMake — `CMakeLists.txt`

| Part | What it does |
|------|--------------|
| `CMAKE_CONFIGURATION_TYPES` / `CMAKE_BUILD_TYPE` | Offers Debug and Release. The default is Release. |
| `PROFILE_DIR = $<IF:$<CONFIG:Debug>,debug,release>` | Folder name of the active configuration. It is a *generator expression*, so it works with multi-config generators too. |
| `TARGET_ARCH`, `TARGET_OS` | Detected from the compiler and platform. They give the `exe/<arch>/<os>/` and `lib/<arch>/<os>/` folders. |
| `RUST_TARGET` | Rust target triple that matches the C++ compiler (Linux GNU, Windows GNU, Windows MSVC). Override with `-DRUST_TARGET=...`. |
| `find_program(CARGO cargo ...)` | Finds `cargo` (also in `~/.cargo/bin` or `%USERPROFILE%\.cargo\bin`). |
| `RUST_SYSTEM_LIBS` | System libraries the Rust std needs: pthread/dl/m on Linux, `kernel32 ntdll userenv ws2_32 dbghelp` on Windows. |
| `function(add_rust_lib name)` | Builds `libs/<name>` with `cargo build --profile dev\|release --target <RUST_TARGET>`. It copies the library to `lib/<arch>/<os>/<profile>/` and defines an imported target `<name>`, with debug and release locations and the include folder `inc/`. It reruns when **any** `.rs` file or `Cargo.toml` changes. |
| `add_rust_lib(simple_m)` | Registers the `simple_m` library. |
| `target_link_libraries(c_proj_001 PRIVATE simple_m)` | Links it into the program. |
| `target_link_options(... -static)` (MinGW only) | Makes the `.exe` independent of MinGW DLLs. |
| `RUNTIME_OUTPUT_DIRECTORY` | Puts the executable into `exe/<arch>/<os>/<profile>/`. |

### 4.7 Presets and the toolchain file

* **`CMakePresets.json`** stores the configurations from section 3 (generator
  options, build type, toolchain file, build folder `build/<preset>`). IDEs such
  as Visual Studio, VS Code (CMake Tools) and CLion read it too.
* **`cmake/toolchain-mingw-w64-x86_64.cmake`** tells CMake to target Windows
  (`CMAKE_SYSTEM_NAME Windows`) and to use `x86_64-w64-mingw32-g++` as the
  compiler. CMake then sets `WIN32` and `MINGW`, and `CMakeLists.txt` picks the
  `x86_64-pc-windows-gnu` Rust target.

### 4.8 The library Makefile (optional)

`libs/simple_m/Makefile` builds the library **without** CMake, using the same
folder layout. It needs GNU `make` (Linux/WSL, or MSYS2 on Windows).

```bash
make -C libs/simple_m                                  # release, host
make -C libs/simple_m debug                            # debug, host
make -C libs/simple_m both                             # debug + release
make -C libs/simple_m TARGET=x86_64-pc-windows-gnu both
make -C libs/simple_m clean
```

---

## 5. Adding more functions to `simple_m`

It takes three steps: **Rust → header → C++**.

### Step 1 — Write the function in Rust (`src/lib.rs`)

```rust
#[unsafe(no_mangle)]
pub extern "C" fn simple_m_multiply(a: u64, b: u64) -> u64 {
    a * b
}
```

### Step 2 — Declare it in the header (`inc/simple_m.h`)

Add the line inside the `extern "C" { ... }` block:

```c
uint64_t simple_m_multiply(uint64_t a, uint64_t b);
```

### Step 3 — Call it from C++ (`src/main.cpp`)

```cpp
std::cout << simple_m_multiply(6, 7) << '\n';
```

Then rebuild with `cmake --build --preset <preset>`. CMake sees that a `.rs` file
changed and rebuilds the Rust library first. Rebuild every platform and profile
you use. Each one has its own copy of the library.

### Tip: prefix your function names

All C functions share one global namespace. A generic name like `add` can clash
with another library or with your own C++ code. Prefixing with the library name
(`simple_m_add`, `simple_m_multiply`, ...) avoids this. If you rename `add`, update
the header and `main.cpp` too.

### Type mapping cheat-sheet

| Rust                  | C / C++ (`<stdint.h>`, `<stdbool.h>`) |
|-----------------------|---------------------------------------|
| `u8` / `i8`           | `uint8_t` / `int8_t`                  |
| `u16` / `i16`         | `uint16_t` / `int16_t`                |
| `u32` / `i32`         | `uint32_t` / `int32_t`                |
| `u64` / `i64`         | `uint64_t` / `int64_t`                |
| `usize` / `isize`     | `size_t` / `ptrdiff_t`                |
| `f32` / `f64`         | `float` / `double`                    |
| `bool`                | `bool`                                |
| `*const T` / `*mut T` | `const T*` / `T*`                     |
| `*const c_char`       | `const char*`                         |
| `#[repr(C)] struct`   | `struct` with the same fields in the same order |

Do **not** use C `long` / `unsigned long` in the header for 64-bit values. They
are 64 bits on Linux but only **32 bits on Windows**. The fixed-size types from
`<stdint.h>` are the same everywhere.

Do **not** pass Rust-only types such as `String`, `Vec`, `&str`, `Option<T>`
(except `Option<&T>` / `Option<fn>`) or trait objects across the boundary. Pass
pointers, lengths and plain `#[repr(C)]` structs instead.

### Example: passing a struct

```rust
#[repr(C)]
pub struct Point { pub x: f64, pub y: f64 }

#[unsafe(no_mangle)]
pub extern "C" fn simple_m_distance(a: Point, b: Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}
```

```c
typedef struct { double x; double y; } Point;
double simple_m_distance(Point a, Point b);
```

### Example: passing an array (pointer + length)

```rust
#[unsafe(no_mangle)]
pub extern "C" fn simple_m_sum(data: *const u64, len: usize) -> u64 {
    if data.is_null() { return 0; }
    let slice = unsafe { std::slice::from_raw_parts(data, len) };
    slice.iter().sum()
}
```

```c
uint64_t simple_m_sum(const uint64_t* data, size_t len);   /* needs <stddef.h> */
```

```cpp
std::vector<uint64_t> v{1, 2, 3, 4};
std::cout << simple_m_sum(v.data(), v.size()) << '\n';
```

### Example: returning a string (and freeing it)

Memory allocated by Rust **must be freed by Rust**. Never call `free()` or
`delete` on it. On Windows in particular, Rust and C++ may use different heaps.
Provide a matching free function:

```rust
use std::ffi::{c_char, CStr, CString};

#[unsafe(no_mangle)]
pub extern "C" fn simple_m_greet(name: *const c_char) -> *mut c_char {
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    CString::new(format!("Hello, {name}!")).unwrap().into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn simple_m_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe { drop(CString::from_raw(s)); }
    }
}
```

```c
char* simple_m_greet(const char* name);
void  simple_m_free_string(char* s);
```

```cpp
char* msg = simple_m_greet("World");
std::cout << msg << '\n';
simple_m_free_string(msg);
```

### Rules for safe FFI functions

1. **Never let a panic cross into C++.** That is undefined behaviour or an abort.
   Avoid `unwrap()` on input you do not control. Return an error code instead, or
   wrap the body in `std::panic::catch_unwind`.
2. **Check pointers for null** before dereferencing them.
3. **Watch for integer overflow.** In **Debug** builds, overflow panics. In
   **Release** builds it wraps silently. Use `checked_add`, `wrapping_add` and
   similar so that both profiles behave the same.
4. **Report errors with return values.** For example, return a status code and
   write the result through an out-pointer:

   ```rust
   #[unsafe(no_mangle)]
   pub extern "C" fn simple_m_div(a: u64, b: u64, out: *mut u64) -> i32 {
       if b == 0 || out.is_null() { return -1; }
       unsafe { *out = a / b; }
       0
   }
   ```

### Testing on the Rust side

Add unit tests next to the functions in `lib.rs` and run them with:

```bash
cd libs/simple_m && cargo test
```

### Optional: generate the header automatically

Writing the header by hand is fine for a few functions. For larger APIs, the tool
[cbindgen](https://github.com/mozilla/cbindgen) generates it from the Rust code:

```bash
cargo install cbindgen
cd libs/simple_m && cbindgen --lang c --output inc/simple_m.h
```

---

## 6. Adding another library like `simple_m`

The `add_rust_lib()` function in `CMakeLists.txt` does all the CMake work. A new
library needs a Rust crate under `libs/`, a header, and **one line** in CMake. The
example below adds `other_m`. Replace the name as needed.

### Step 1 — Create the Rust crate

```bash
cargo new --lib libs/other_m
mkdir -p libs/other_m/inc
```

Edit `libs/other_m/Cargo.toml` and add:

```toml
[lib]
crate-type = ["staticlib", "rlib"]
```

The folder name, the package `name` in `Cargo.toml` and the name passed to
`add_rust_lib()` must be the same. Cargo turns a `-` into `_` in library file
names, so use `_` in the name from the start.

### Step 2 — Write the Rust code (`libs/other_m/src/lib.rs`)

```rust
#[unsafe(no_mangle)]
pub extern "C" fn other_m_mul(a: u64, b: u64) -> u64 {
    a * b
}
```

### Step 3 — Write the header (`libs/other_m/inc/other_m.h`)

```c
#ifndef OTHER_M_H
#define OTHER_M_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint64_t other_m_mul(uint64_t a, uint64_t b);

#ifdef __cplusplus
}
#endif

#endif /* OTHER_M_H */
```

### Step 4 — Register it in `CMakeLists.txt`

```cmake
# --- Rust libraries ---
add_rust_lib(simple_m)
add_rust_lib(other_m)          # new

# --- main program ---
add_executable(c_proj_001 src/main.cpp)
target_link_libraries(c_proj_001 PRIVATE simple_m other_m)   # add other_m
```

### Step 5 — Use it in C++

```cpp
#include "simple_m.h"
#include "other_m.h"

std::cout << other_m_mul(6, 7) << '\n';
```

### Step 6 — Build

```bash
cmake --preset linux-debug && cmake --build --preset linux-debug
```

The new library is built automatically for every platform and profile, with no
further changes.

### Optional: a Makefile for standalone builds

To build the new library without CMake too, copy the Makefile and replace the name:

```bash
sed 's/simple_m/other_m/g' libs/simple_m/Makefile > libs/other_m/Makefile
```

### Note: many Rust libraries in one program

Every Rust `staticlib` contains its own copy of the Rust standard library. Linking
two or three of them usually works. That has been tested here with two libraries
on Linux. Each copy makes the binary larger, though, and in some cases the linker
reports *duplicate symbol* errors. This is more likely with MSVC
(`LNK2005 ... already defined`). If that happens, or once you have many libraries,
merge them into a single **umbrella crate**. It depends on the others as normal
Rust crates (`rlib`) and is the only `staticlib`:

```toml
# libs/all_m/Cargo.toml
[package]
name = "all_m"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["staticlib"]

[dependencies]
simple_m = { path = "../simple_m" }
other_m  = { path = "../other_m" }
```

```rust
// libs/all_m/src/lib.rs — re-export so the symbols end up in the library
pub use simple_m::*;
pub use other_m::*;
```

In CMake, use `add_rust_lib(all_m)` and link only `all_m`. C++ still includes each
library's own header. `all_m` has no headers of its own, so add the other
libraries' `inc/` folders to the include path, e.g.
`target_include_directories(c_proj_001 PRIVATE libs/simple_m/inc libs/other_m/inc)`.

---

## 7. Adding another platform or architecture

* **ARM64 Linux** (e.g. Raspberry Pi 64-bit): building on the device works out of
  the box. It produces `exe/aarch64/linux/...`. For cross builds, write a
  toolchain file like the MinGW one (with `aarch64-linux-gnu-g++`) and run
  `rustup target add aarch64-unknown-linux-gnu`.
* **ARM64 Windows** (MSVC): `cmake -S . -B build-arm64 -A ARM64` on Windows and
  `rustup target add aarch64-pc-windows-msvc`. It produces `exe\aarch64\windows\...`.
* **Any other Rust target:** pass `-DRUST_TARGET=<triple>`. Make sure it matches the
  C++ compiler's architecture and ABI.

---

## 8. Troubleshooting

| Symptom | Cause / fix |
|---------|-------------|
| `undefined reference to 'xyz'` / `LNK2019: unresolved external symbol xyz` | The Rust function is missing `#[unsafe(no_mangle)]` or `pub`, or the name in the header differs from the Rust name. |
| `undefined reference to 'pthread_...'`, `dlsym`, ... (Linux) | The system libraries are not linked. Check `RUST_SYSTEM_LIBS`. |
| `undefined reference to '__imp_...'` / `LNK2019 ... __imp_...` (Windows) | A Windows system library is missing from `RUST_SYSTEM_LIBS`. Run the `--print native-static-libs` command from section 4.5 and add what it lists. |
| `error[E0463]: can't find crate for 'std'` while building the Rust lib | The Rust target is not installed: `rustup target add x86_64-pc-windows-gnu` (or the triple shown in the CMake output). |
| `x86_64-w64-mingw32-g++: not found` | MinGW-w64 is missing: `sudo apt install g++-mingw-w64-x86-64`. |
| `Could not find CARGO` | `cargo` is not on the `PATH`. Install Rust via rustup, or pass `-DCARGO=/path/to/cargo`. |
| Preset not listed by `cmake --list-presets` | Presets only show on the system they are made for (Linux vs. Windows). |
| `LNK4098: defaultlib 'MSVCRT' conflicts with use of other libs` | The C runtime is mixed. Keep `CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL` (section 4.5). |
| `.exe` asks for `libstdc++-6.dll` / `libgcc_s_seh-1.dll` | The MinGW build was not linked statically. Keep the `-static` link option. |
| C++ sees a mangled name (e.g. `_Z3addmm`, `?add@@YA_K_K0@Z`) | The header's `extern "C"` block is missing. |
| Wrong results or crashes, only on Windows | The header uses `long` for 64-bit values (32 bits on Windows). Use `int64_t` / `uint64_t`. |
| Wrong results or crashes | The header types do not match the Rust types, or a struct is missing `#[repr(C)]`. |
| Program aborts with a Rust panic message | A panic reached the FFI boundary. See the "Rules for safe FFI functions" in section 5. |
| Changes in Rust are not picked up | CMake watches all `.rs` files under `libs/<name>/src/`. For a brand-new file, reconfigure once (`cmake --preset <preset>`) or just build again. `CONFIGURE_DEPENDS` usually notices it. |
| `multiple definition of ...` / `LNK2005` with several Rust libraries | Use an umbrella crate (section 6). |
