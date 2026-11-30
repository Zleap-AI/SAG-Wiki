This directory contains libchm 0.3.1 from crates.io under the upstream MIT license.
The local patch checks the reset-table offsets against the archive size before
allocating their buffer. Remove the vendored copy when an upstream release
includes that check.
