## Unreleased

Bug fixes:

- Fix decoding of TCF EU v2 publisher restrictions, which returned wrong vendor IDs without
  reporting an error; vendor IDs are now read as bare ranges, as defined by the TCF
  specification and encoded by the reference implementations

## v0.2.0 - (2026-12-22)

Breaking changes:

- Rename the `MspaMode` enum to `MspaSupport` in existing US sections; `MspaMode` now describes
  the MSPA mode (opt-out option or service provider) of the new header-based US sections

New features:

- Add support for US MD, IN, KY and RI sections, with a header segment, or without one (as
  produced by the JavaScript reference implementation), where sub-sections are identified by
  their position

Bug fixes:

- Fix decoding of Fibonacci-coded ranges containing consecutive single IDs, which could produce
  wrong section IDs when reading the GPP header
- Fix decoding of TCF CA vendor consents, publisher restrictions and disclosed vendors, which
  use Fibonacci-coded optimized ranges; strings produced by older reference implementations
  (fixed-integer ranges) are still supported
- Report errors when decoding invalid TCF CA publisher restrictions instead of ignoring them
- Report Fibonacci integer overflows as errors
- Fix the `Sections` iterator `len()`, which returned the total number of sections instead of
  the number of remaining ones

## v0.1.2 - (2025-12-15)

- No actual change, re-publish to fix the readme

## v0.1.1 - (2025-12-14)

- Improve documentation

## v0.1.0 - (2025-09-28)

First release!
