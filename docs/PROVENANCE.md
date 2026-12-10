# Prototype provenance and migration
Source: Vaumis/VAUIL branch spec/ai-communication, draft PR #5 (https://github.com/Vaumis/VAUIL/pull/5). Source files inspected during documentation bootstrap:
- rfcs/0007-ai-communication.md: provider-neutral typed communication, explicit effects, security and interoperability requirements.
- docs/FOUNDATION.md: mandatory AI communication invariant.
- native/src/message.rs: experimental Rust envelope, six message kinds, bounded identifiers/payload, VAIL binary magic, deterministic encode/decode and basic tests.
- native/src/session.rs: in-memory task lifecycle, caller-supplied authenticated principal, participant checks and bounded duplicate tracking.
- native/src/policy.rs: directional host grants and task-count quota, basic tests.

These are research prototypes, not production security or stable MAUMIS syntax. No verified test execution is recorded here. Payload remains opaque bytes; no typed semantic schema, real authentication, encryption, durable replay, tenant isolation, revocation, token accounting, transport or model adapters. Nested tasks unsupported. Grant validation is weaker than envelope identifier validation. VAIL magic is legacy experimental naming, not a frozen format.

Migration plan: verify license and ownership; preserve source commit references and attribution; copy into a scoped branch or preserve history via reviewed Git migration; adapt module naming and tests; run conformance and security review; link both repositories; retain original until replacement is reviewed. This documentation bootstrap does not copy code or alter VAUIL. Apache-2.0 is proposed but not assumed granted.
