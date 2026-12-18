## Unreleased

- Fix decoding of `MspaCoveredTransaction` in US MD, IN, KY and RI sections, which was read
  as a single bit instead of a 2-bit integer, shifting all following fields
- Fix decoding of the optional sensitive data consents sub-section in US IN, KY and RI sections,
  which does not start with a sub-section type
- Fix decoding of TCF CA vendor consents, publisher restrictions and disclosed vendors, which
  use Fibonacci-coded optimized ranges; strings produced by older reference implementations
  (fixed-integer ranges) are still supported
- Support US MD, IN, KY and RI sections encoded without a header segment (as produced by the
  JavaScript reference implementation), where sub-sections are identified by their position

## v0.1.1 - (2025-12-14)

- Improve documentation

## v0.1.0 - (2025-09-28)

First release!
