# Architecture
Status: proposed architecture; not implemented as a whole.

## Layers and trust boundaries
- Semantic layer: typed values, schemas, intent, contracts, constraints, uncertainty, evidence and artifact references.
- Protocol layer: version negotiation, envelopes, correlation, lifecycle, acknowledgments, errors, cancellation, replay and idempotency.
- Codec layer: canonical representation, human-readable diagnostic encoding and compact binary candidates. Transport framing is separate.
- Security layer: authenticated principals, authorization, tenant isolation, key management, policy and quotas; independent of model-generated text.
- Transport layer: local IPC, authenticated network channels, optional brokers and streaming; transport adapters expose delivery guarantees.
- Runtime: deterministic validation and dispatch, bounded scheduling, durable state, backpressure, deadlines, cancellation and audit.
- Model adapters: translate validated semantic objects to provider-supported inputs and outputs; validate outputs again. Inference is an explicit effect.
- SDK/tooling: schemas, generators, inspectors, CLI, test vectors, conformance suites, debuggers and integration adapters.

## Processing contract
Receive bounded frame -> authenticate channel and bind principal -> decode under limits -> verify version/schema/identity/recipient -> check replay and policy -> reserve resources atomically -> validate task state -> dispatch only authorized effects -> validate result -> commit state and audit -> respond. Reject safely on failure; avoid leaking secrets through errors. Authentication may precede decoding of application payload, depending on transport; no untrusted payload reaches execution.

## Deployment
Local peer-to-peer, client/server, brokered or federated deployment profiles. No mandatory central authority; trust roots and identity provisioning are deployment-specific. Cross-tenant access denied by default. Separate data and control planes where appropriate. External artifact fetches require explicit permission, integrity checks and size limits.

## Implementation direction
Rust is the proposed bootstrap for memory safety and performance, not a final mandated language. Prefer small audited dependencies and portable interfaces. VAUIL integration uses a versioned ABI or protocol boundary; eventual VAUIL implementation is conditional on maturity and conformance. Independent SDKs need not embed Rust or VAUIL. Optimize only after measurement. No custom cryptography.

## Repository layout
spec/ normative drafts; docs/ architecture; rfcs/ decisions; core/ deterministic engine; transport/ adapters; security/ policy and threat tests; sdk/ language bindings; tests/ conformance; fuzz/ adversarial harnesses; benchmarks/ reproducible research. Create implementation directories as needed, not empty placeholders.
