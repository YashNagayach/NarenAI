#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
binary=$(mktemp "${TMPDIR:-/tmp}/naren-capture-test.XXXXXX")
trap 'rm -f "$binary"' EXIT
xcrun clang -fobjc-arc -mmacosx-version-min=14.4 -Wall -Wextra -Werror -Wno-deprecated-declarations \
    reader_frame.m private_reader.m tests/capture_probe.m -framework ScreenCaptureKit \
    -framework AppKit -framework AVFoundation -framework QuartzCore -framework CoreText \
    -framework CoreVideo -framework CoreMedia -framework CoreGraphics -framework Foundation -o "$binary"
"$binary"
