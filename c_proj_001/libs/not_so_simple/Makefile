# Builds the Rust static library and copies it to lib/<arch>/<os>/<profile>/
# (Standalone use. The CMake build calls cargo directly and does not need make.)
#
#   make                                     -> release build for the host
#   make debug / make release                -> one profile
#   make both                                -> debug and release
#   make TARGET=x86_64-pc-windows-gnu both   -> Windows (MinGW) libraries
#   make TARGET=x86_64-pc-windows-msvc       -> Windows (MSVC) library
#   (install a target first: rustup target add <triple>)

PROFILE ?= release
HOST    := $(shell rustc -vV | sed -n 's/^host: //p')
TARGET  ?= $(HOST)
ARCH    := $(firstword $(subst -, ,$(TARGET)))

ifneq (,$(findstring windows,$(TARGET)))
  OS := windows
else ifneq (,$(findstring darwin,$(TARGET)))
  OS := macos
else
  OS := linux
endif

ifneq (,$(findstring msvc,$(TARGET)))
  LIBNAME := not_so_simple.lib
else
  LIBNAME := libnot_so_simple.a
endif

CARGO_FLAGS := --target $(TARGET)
ifeq ($(PROFILE),release)
  CARGO_FLAGS += --release
endif

BUILD_DIR := target/$(TARGET)/$(PROFILE)
OUT_DIR   := lib/$(ARCH)/$(OS)/$(PROFILE)

.PHONY: all build debug release both clean
all: build

build:
	cargo build $(CARGO_FLAGS)
	mkdir -p $(OUT_DIR)
	cp $(BUILD_DIR)/$(LIBNAME) $(OUT_DIR)/
	@echo "Library: $(OUT_DIR)/$(LIBNAME)"

debug:
	$(MAKE) build PROFILE=debug

release:
	$(MAKE) build PROFILE=release

both: debug release

clean:
	cargo clean
	rm -rf lib
