# RFC 0005 — Experimental codec conformance vectors

Status: experimental; pending CI and review. Complements RFC 0001 and does not select a stable wire encoding.

## Byte layout under test

The existing legacy envelope consists of ASCII VAIL, little-endian u16 version (1), one-byte kind (0 Task, 1 Result, 2 Review, 3 Clarification, 4 Cancel, 5 Error), four one-byte-length-prefixed ASCII identifiers (id, sender, recipient, correlation; empty correlation means absent), little-endian u32 payload byte length and exact payload. Identifier bounds: 1–128 bytes, ASCII alphanumeric, hyphen, underscore, period or colon. Only correlation may be absent; non-task kinds require it; correlation cannot equal id. Payload limit: 65536 bytes.

Typed payload v1 starts with one byte version (1) and one byte kind (same tags). Only Task includes a big-endian u32 maximum tokens and big-endian u64 maximum milliseconds, both nonzero. All kinds then contain a big-endian u16 byte length and UTF-8 main text, one byte item count, and that many u16-length-prefixed UTF-8 strings. Task constraints and Result evidence support up to 32 items; other kinds must have zero items. Text must be nonblank after Rust Unicode trimming, at most 4096 bytes, with no control characters except tab and newline. Total text bound: 16384 bytes. No Unicode normalization is specified; preserves exact UTF-8 bytes. No trailing bytes accepted. Envelope and payload kind must match.

## Evidence and limitations

Fixed hex fixtures for six kinds are in core/tests/golden_vectors.rs. Constants were calculated separately from the Rust codec using the explicit byte layout; the fixtures include Persian UTF-8, a budget, constraints, evidence, and correlation. Tests assert both expected encoding and decoding plus re-encoding, truncation of every prefix, trailing bytes, wrong version, invalid UTF-8, invalid budget and cross-layer kind mismatch. The second implementation required by the roadmap is still outstanding: these fixtures are not an independent full implementation.

Alternatives: freeze a canonical encoding now, or collect fixtures for the current experimental codec before comparing alternatives. Choose the latter; no production compatibility promise. Fixtures contain synthetic data only. Valid bytes are not credentials, and parsing cannot establish truth, authority, privacy or semantic equivalence across models. No changes to resource limits or execution behavior.

Acceptance: positive and negative vectors pass the locked offline workspace tests in debug and release on Linux, Windows and macOS. Any future incompatible codec proposal must use different version/profile and new fixtures, not silently rewrite these.
