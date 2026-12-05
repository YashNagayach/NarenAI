#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
binary=$(mktemp "${TMPDIR:-/tmp}/naren-reader-test.XXXXXX")
trap 'rm -f "$binary"' EXIT
xcrun clang -fobjc-arc -mmacosx-version-min=13.0 -Wall -Wextra -Werror -Wno-deprecated-declarations \
    reader_frame.m private_reader.m tests/reader_test.m -framework AppKit -framework AVFoundation \
    -framework QuartzCore -framework CoreText -framework CoreVideo -framework CoreMedia \
    -framework CoreGraphics -framework Foundation -o "$binary"
"$binary" "$@"
