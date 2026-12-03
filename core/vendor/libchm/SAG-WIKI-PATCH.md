This directory contains libchm 0.3.1 from crates.io under the upstream MIT license.
The local patch checks the reset-table offsets against the archive size before
allocating their buffer. It also adds `ChmFile::visit_entries`, which lets the
converter apply its resource limits and cancellation checks before each directory
block and as matching entries are parsed. The existing enumeration methods use
the same traversal and preserve their selection and ordering.
Remove the vendored copy when an upstream release provides both changes.
