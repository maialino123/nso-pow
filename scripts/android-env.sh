#!/bin/sh
# Source this to build for Android: `. scripts/android-env.sh <ndk-dir>`.
# Points cargo and the cc crate at the NDK's clang for API level 24 and asks the
# linker for 16 KB page alignment (required by Google Play for Android 15+).
#
# The NDK version is pinned by the caller (the release workflow installs
# 27.0.12077973 with sdkmanager; it never uses a runner's "latest" NDK).

ndk=${1:?usage: . scripts/android-env.sh <ndk-dir>}
case "$(uname -s)" in
    Darwin) host_tag=darwin-x86_64 ;;
    Linux) host_tag=linux-x86_64 ;;
    *) echo "android-env: unsupported host" >&2; return 1 2>/dev/null || exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host_tag/bin"
api=24
page='-C link-arg=-Wl,-z,max-page-size=16384'

export AR_aarch64_linux_android="$bin/llvm-ar"
export CC_aarch64_linux_android="$bin/aarch64-linux-android$api-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android$api-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="$page"

export AR_x86_64_linux_android="$bin/llvm-ar"
export CC_x86_64_linux_android="$bin/x86_64-linux-android$api-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$bin/x86_64-linux-android$api-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="$page"
