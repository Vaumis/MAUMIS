# RFC 0001 — Semantic envelope
Status: proposed; no stable wire compatibility promise.

Separate semantic schema, envelope, canonical codec, authenticated transport and host authorization. Required fields: protocol version, profile, message ID, session ID, sender and recipient identifiers, kind, schema ID/version, payload. Optional correlation, parent, expiry, capability references, budgets and evidence references require kind-specific validation. Sender claims never authenticate a principal. Tenant context must be bound by the host. Reject unknown critical fields, unsupported versions, duplicate keys, malformed UTF-8, oversized input and ambiguous encodings. No implicit execution or hidden reasoning exchange.

Candidate encodings: deterministic CBOR (RFC 8949), canonical JSON (RFC 8785), and bounded custom binary. Compare independent implementations, canonical vectors, parser complexity, size and latency; measure model tokenizer cost separately including adapter overhead. Do not stabilize legacy VAIL framing. Prefer established standards if evidence supports them.

Threats: spoofing, replay, downgrade, resource exhaustion, cross-tenant access, schema confusion and prompt injection. Codec validation is not authentication; durable replay and authorization belong to separate layers. Unknown critical capabilities fail closed.

Acceptance: typed task/result schema, positive and negative golden vectors, bounded allocation, deterministic encoding, rejection of noncanonical inputs, two independent implementations and offline interoperability. Version negotiation must not silently downgrade. No production security claim before review. VAUIL integration uses versioned interfaces without copying the core or requiring either project for standalone operation.
