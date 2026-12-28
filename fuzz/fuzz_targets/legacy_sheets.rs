// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
#![no_main]
// Feeds arbitrary bytes to one file reader (see src/fuzzing.rs). A panic, a hang or a runaway use of memory is a find.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    crosspatch::fuzzing::legacy_sheets(data);
});
