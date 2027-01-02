# Crosspatch

**Diagrams for Mac, built for networks and infrastructure.**

Crosspatch is a desktop diagram editor for people who draw networks, racks and servers. It opens and saves Visio drawings, builds
network diagrams from text you paste, and checks what it drew. It runs entirely on your Mac: the program has no network code at all,
and the installed app runs in the macOS App Sandbox with no network permission.

> **Status: early (0.x).** It is used by one person so far. The installer is not yet signed by Apple (macOS asks you to right-click
> and choose Open the first time), and saved Visio files have been checked only in Visio for the web, not yet in desktop Visio for
> Windows. Expect rough edges.
>
> **How it is made:** Crosspatch is written almost entirely by an AI coding assistant (Claude), directed and tested by its owner; it
> is checked by 950 automated tests, fuzzing and security audits, but has not had a line-by-line human code review.

## What it does

- **Draw:** shapes, connectors, containers, layers, pages, text with columns and tab stops, alignment and layout tools, and built-in
  shape sets for networks, racks, cabling, cloud, servers, UML, BPMN, floor plans, electrical and piping drawings.
- **Build networks from text:** paste `show cdp neighbors`, `show lldp neighbors`, running configs (Cisco-style, Arista, Juniper,
  MikroTik, FortiGate, Aruba and others), routing and VLAN tables, and it draws the topology; then run checks such as weak points,
  path tracing, failure tests, IP planning and drift against a saved drawing.

  ![Pasting CDP output into Crosspatch and getting a network diagram](docs/neighbor-demo.gif)

  <sub>One continuous recording with sample data. Pauses are sped up.</sub>

- **Servers:** read host output and inventory files, see service dependencies and what depends on what, and plan host capacity.
- **Files:** open and save Visio (`.vsdx`, with saved files checked in Visio for the web; older `.vsd`, `.vss`, `.vdx` are read),
  draw.io, and its own `.diagram` files; export PDF, PNG, SVG, HTML, DXF and calendar (`.ics`) files; link shapes to CSV, Excel and
  SQLite data.
- **Your own stencils:** import Visio stencils and icon packs you have downloaded (Shapes panel > Import). No vendor stencils are
  included or bundled.
- **Private by design:** nothing you draw or paste leaves your Mac. Saved copies and recovery files stay in the app's own folder.

## Try it without your own data

Crosspatch comes with three made-up demo drawings, so you can try the features before drawing anything of your own:

1. Open the **File** tab and click **From Template**.
2. Scroll to the end of the gallery and open the **Demo Templates** folder.
3. Choose **Example network (27 devices)**, **Example servers (a small data center)** or **Example network and servers (where they overlap)**.

The example network has four pages (core and distribution, two access buildings, branch sites) with port names, speeds, roles and
addresses, and some deliberate mistakes for the checks to find. On the **Network** tab try Find Weak Points, Failure Test and
Trace Path (pick a switch on one page and a device on another), and see what the checks say when they are unsure whether two
shapes are the same device. The example servers drawing is for the **Servers** tab (Host Capacity and Dependencies). The small
overlap drawing has two pages, a network with one single-uplink switch and two virtualization hosts that each need the switch they
plug into: Find Weak Points flags the switch, and Servers > Dependencies (choose it under "If this fails") shows the host and
virtual machines that stop with it. The hosts are on VLAN 20 and the virtual machines on VLAN 30. Write only that a host needs its
switch: Dependencies works out what the switch needs to reach the edge router from the drawn lines. Everything stays on your Mac.

## Install

Download the latest `Crosspatch-<version>.dmg` from the Releases page, open it and drag Crosspatch onto Applications.

## Build from source

You need macOS and a recent stable [Rust](https://rustup.rs) toolchain.

```sh
cargo run --release          # build and start the app
./check.sh                   # build, tests, lints, dependency and security checks, and that the docs' test count and version are current (needs cargo-deny)
installer/build_installer.sh # make the disk image (ad-hoc signed unless you give it a signing identity)
```

To report a security problem, see [SECURITY.md](SECURITY.md). The `security-remediation/` folder holds the security notes, the audit run
book, the change history of the security work and the data-flow description. `fuzz/` holds the fuzz targets for every reader of outside files (`./fuzz.sh`, needs the nightly toolchain and
`cargo-fuzz`). The change history is in `CHANGELOG.md`.

## License

[MIT](LICENSE). Crosspatch contains open-source packages and fonts that keep their own licenses (see
`installer/THIRD-PARTY-NOTICES.txt`). Microsoft, Visio, AutoCAD, Apple and other product names belong to their owners and are used
only to say what a file works with; Crosspatch is not affiliated with or endorsed by them.
