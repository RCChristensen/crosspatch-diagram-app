# Fuzzing the file readers

A fuzzer feeds a reader millions of slightly or wildly broken files, made by mutating a few good ones, and watches for a crash, a hang
or a runaway use of memory. Each target here runs one reader (see `src/fuzzing.rs`): `vsdx` (a mutated zip: refused at the zip layer almost every time, so shallow), `vsdx_parts` (a valid zip around one mutated XML part: the deep one), `vdx`, `vsd` (old binary Visio), `drawio`,
`emf` (pictures), `sqlite`, `csv`, `workbook` (Excel), `stencil` (downloaded stencil ZIPs), `text_diagram`, `macro_text`, `formula`, `address`, `file_graph` (docker-compose, Kubernetes, Terraform, Ansible and JSON or YAML trees), `png_doc` (a drawing inside a picture), `process_table`, `text_layout`, `date_text` and `saved_stencil` (stencils saved in the app's own folder). The full list is at the top of `fuzz.sh`; a test keeps it, `fuzz/Cargo.toml` and the plan in `fuzz_deep.sh` the same.

One-time setup (downloads two tools; the app itself never needs the network):

    rustup toolchain install nightly --profile minimal
    cargo install cargo-fuzz --locked

**Do you need hour-long runs?** No, not as a routine. Fuzzing finds most of what it will find early, then slows down; hours matter
only for the last few rare bugs. A sensible routine: `./fuzz_deep.sh` (below) once before a release that changes readers, and
`./fuzz.sh <target> quick` again after you change a reader. `./fuzz.sh` runs one target at a time and tells you when a target is still
finding new code paths at the end of its run (then give that one a longer run) and when it has stopped (then more time will not add much).
`./fuzz.sh all standard` (10 minutes a target) takes about six hours for all 35; use `long` (an hour a target) for one or two readers
overnight rather than for all of them.

**Full depth, unattended:** `./fuzz_deep.sh` runs every target (5 at a time) for as long as its reader deserves, nearly four hours, and writes
`fuzz/logs/deep.log`; `PLAN=$'icon 1800\nvsdx 3600' ./fuzz_deep.sh 2` runs just a list you choose (target and seconds per line).

Run (from the `app` folder):

    ./fuzz.sh vsdx 300        # one target for 300 seconds
    ./fuzz.sh all 120         # every target, 120 seconds each
    ./fuzz.sh all standard    # every target, 10 minutes each (quick = 1 minute, long = 1 hour)

A run prints one line per target and keeps the detail in `fuzz/logs/<target>.log`. **The first run builds the fuzz programs, which takes
several minutes with nothing on screen; a full `all` run is about (targets x seconds) plus that build, so `./fuzz.sh all 120` is roughly
an hour and a quarter.** `./fuzz.sh` first makes the starting files (`cargo test make_fuzz_seeds -- --ignored`), then runs. A find is saved in
`fuzz/artifacts/<target>/`; reproduce it with `cargo +nightly fuzz run <target> fuzz/artifacts/<target>/<file>`, fix the reader, and add
a regression test (the tests in `src/tests/security.rs` show how). The corpus, artifacts and build output are not kept in git.

**Why `vsdx_parts` exists, and what "in depth" means here.** A .vsdx is a zip of XML parts. If the fuzzer mutates the zip itself, nearly every input is
refused at the zip layer and the XML reading is barely tested. `vsdx_parts` keeps a valid zip around one XML part (picked by the first byte) so the
mutations land in the XML reader (and `-dict` gives it the words Visio files are made of). The same idea, a dictionary, is used for `vdx` and `drawio`.
Going deeper still means: longer runs (`standard`, `long`), real Visio and draw.io files as seeds (the seeds here are the app's own files), and
fuzzing the other readers' inner functions directly.
