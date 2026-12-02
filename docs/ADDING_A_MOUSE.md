# Adding a mouse model

The controller and the GUI do not know any brand. A new mouse needs:

1. **Protocol module** (only if the protocol is new), e.g. `src/hardware/<brand>.rs`.
   It implements `Transport` for the config channel and a `RateSink` for the polling rate.
   Reuse `protocol.rs` if the mouse speaks the same CompX-style framing.
2. **Registry entry** in `src/hardware/registry.rs`:
   - `vendor_id`, `product_id`, `name`, `family` (rate table), `connection`.
   - `verification: Verification::Unverified` until a real device was tested.
3. **Tests** in `tests/` for the codec and the rate table, using `MockTransport`-style fakes.

## Rules

- Start with reads only (rate, battery). Write only after a read confirms the protocol.
- Mark a model `Verified` only after a rate read **and** a write were tested on that exact device.
- Do not invent bytes or rate codes. Unknown codes are left out of the table.
- Check the license of any code taken from another project before using it.

## Checklist for a new model

- [ ] Config channel found (usage page and usage in `detect.rs` or the new module)
- [ ] Read rate returns a code that maps to a value in the table
- [ ] Read battery works (or is marked unsupported)
- [ ] Write rate, then read back, same value
- [ ] Registry entry set to `Verified` only after the above
