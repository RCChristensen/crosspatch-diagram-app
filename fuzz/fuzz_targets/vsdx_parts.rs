// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
#![no_main]
// A valid .vsdx whose one XML part (picked by the first byte) is the fuzzer's input: goes deep into the XML reading (see src/fuzzing.rs).
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    crosspatch::fuzzing::vsdx_parts(data);
});
