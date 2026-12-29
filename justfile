# Mirrors the CI checks in .github/workflows/ci.yml.
# Install just: https://github.com/casey/just
#
# Cross-compilation prerequisites (required for clippy-all / clippy-linux / clippy-windows):
#
#   Linux cross-compilers (via messense/macos-cross-toolchains tap):
#     brew tap messense/macos-cross-toolchains
#     brew install x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu
#
#   Windows cross-compiler (MinGW-w64):
#     brew install mingw-w64
#
# After installing, verify with: just setup-check

# Compiler paths expected by the messense/macos-cross-toolchains tap
linux_x86_cc    := "x86_64-linux-gnu-gcc"
linux_aarch64_cc := "aarch64-unknown-linux-gnu-gcc"
windows_x86_cc  := "x86_64-w64-mingw32-gcc"

# ---------------------------------------------------------------------------
# Main recipes
# ---------------------------------------------------------------------------

# Run all CI checks (fmt + clippy on all targets + native tests)
ci: fmt clippy-all test

# Check formatting (nightly required for unstable rustfmt options in rustfmt.toml)
fmt:
    cargo +nightly fmt --check

# Apply formatting
fmt-fix:
    cargo +nightly fmt

# Run tests (native target only)
test:
    cargo test

# Run clippy on a single target (usage: just clippy <target>)
clippy target:
    cargo clippy --target {{target}} -- -D warnings

# Run clippy on native macOS target only
clippy-native:
    just clippy aarch64-apple-darwin

# Run clippy on Linux targets (requires osxct cross-compilers)
clippy-linux:
    CC_x86_64_unknown_linux_gnu={{linux_x86_cc}} \
        cargo clippy --target x86_64-unknown-linux-gnu -- -D warnings
    CC_aarch64_unknown_linux_gnu={{linux_aarch64_cc}} \
        cargo clippy --target aarch64-unknown-linux-gnu -- -D warnings

# Run clippy on Windows target (requires llvm-mingw or mingw-w64)
clippy-windows:
    CC_x86_64_pc_windows_gnullvm={{windows_x86_cc}} \
        cargo clippy --target x86_64-pc-windows-gnullvm -- -D warnings

# Run clippy across all targets
clippy-all: clippy-native clippy-linux clippy-windows

# ---------------------------------------------------------------------------
# Setup helpers
# ---------------------------------------------------------------------------

# Check that all required cross-compilers are present
setup-check:
    #!/usr/bin/env sh
    ok=1
    for tool in {{linux_x86_cc}} {{linux_aarch64_cc}} {{windows_x86_cc}}; do
        if command -v "$tool" >/dev/null 2>&1; then
            echo "  ok  $tool"
        else
            echo "  MISSING  $tool"
            ok=0
        fi
    done
    if [ "$ok" = "0" ]; then
        echo ""
        echo "Install missing tools — see comments at the top of justfile."
        exit 1
    fi
