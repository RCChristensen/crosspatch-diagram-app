#![no_main]
// A valid .vsdx whose one XML part (picked by the first byte) is the fuzzer's input: goes deep into the XML reading (see src/fuzzing.rs).
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    diagramcraft::fuzzing::vsdx_parts(data);
});
