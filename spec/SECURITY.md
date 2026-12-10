# Security requirements and threat model
Status: mandatory design direction; mechanisms require implementation and independent review. No absolute security guarantee.

## Assets and adversaries
Protect identities, keys, capabilities, task state, confidential payloads, artifacts, budgets, audit records and service availability. Assume malicious or compromised agents, hostile peers, prompt injection, forged messages, replay, downgrade, cross-tenant attempts, compromised dependencies, malformed inputs, denial of service and insiders with limited privileges. Document trust roots, host compromise limitations and deployment assumptions.

## Controls
- Authenticate principals using reviewed mechanisms; bind sender, recipient, tenant, session, version and relevant metadata to authenticated context. Use TLS 1.3 or appropriate reviewed secure transport; mTLS or equivalent where required. End-to-end encryption for untrusted intermediaries is a separate profile. Use vetted AEAD and libraries; no bespoke crypto. Key rotation, revocation, forward secrecy and crypto agility; evaluate standardized post-quantum migration without claiming current support.
- Deny by default. Host-issued scoped, expiring, revocable capabilities; delegation only attenuates. Separate model suggestions from authorization. Require explicit human or policy approval for sensitive effects; sandbox execution, filesystem/network allowlists, least privilege and tenant isolation.
- Durable replay protection scoped to identity/session, expiry and nonce/sequence; atomic state and quota reservation; bounded replay storage; reject downgrade. Define clock skew and crash recovery. Never trust a claimed sender or capability token without verification.
- Treat all content, tool outputs, retrieved documents and model responses as untrusted. Validate schemas and artifact digests; isolate instructions from data; enforce policy outside models. Prompt injection cannot be eliminated by encoding alone.
- Limit frame sizes, depth, allocations, decompression, streams, concurrency, fan-out, retries, time, tokens and money. Backpressure and circuit breakers. Prevent SSRF, path traversal, unsafe deserialization and unauthorized tool use. Fail closed and avoid partial commits.
- Privacy by default: data minimization, explicit retention, deletion, redacted logs, secret storage, no mandatory telemetry. Audit identity, policy decisions, state transitions and resource use without logging secrets or hidden reasoning.
- Supply chain: pinned/reviewed dependencies, SBOM, vulnerability scanning, signed release artifacts, reproducible builds where feasible, protected branches, independent review and least-privilege CI. Track CVEs/CWEs and applicable OWASP API, LLM and agentic guidance; use NIST SSDF, SLSA and MITRE ATLAS as evaluation references, not certification claims.

## Verification and release gates
Threat model review per feature; unit, negative, property, fuzz, differential, concurrency, crash/replay and adversarial tests; independent security review before stable release. Block known exploitable release-critical vulnerabilities; triage all findings with severity, exploitability and remediation evidence. Publish supported versions and responsible disclosure channel before public production use. Never publish exploit-sensitive details or credentials prematurely.

## Open design questions
Identity federation, key distribution, canonical signed bytes, capability format, durable replay backend, revocation propagation, secure transport profiles and formal state-machine verification require separate RFCs. Existing prototype has none of these production guarantees.
