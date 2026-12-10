# Semantic protocol — requirements draft
Not a stable wire specification. MUST denotes a project requirement, not an assertion of implementation.

## Semantic model
Define typed primitives, records, lists, maps, discriminated unions, schema identifiers and versioned extensions. Explicitly distinguish missing/null, integer/decimal/float, bytes/text, units, timestamps and uncertainty. Reject ambiguous duplicate fields, invalid encodings, excessive nesting and unknown critical extensions. Specify canonical ordering, numeric normalization, Unicode policy and hashing domain before stabilization.

Envelope fields to specify: protocol version/profile, message ID, conversation/session ID, sender and intended recipient, tenant/trust domain, correlation and parent task, message kind, schema ID/version, creation/expiry, replay nonce or sequence, capability references, resource limits, payload or integrity-bound artifact references, provenance and authentication binding. Fields are candidates until RFC approval. Sender claims are never credentials.

Kinds: task, acceptance/rejection, clarification, proposal, disagreement, review, progress, result, error, cancel, cancellation acknowledgment, capability/schema negotiation. Extensions require explicit negotiation. A task declares objective, input/output schemas, constraints, deadline, allowed effects, budgets, acceptance tests and evidence requirements. Results carry status, structured output, uncertainty, provenance and validation evidence; never require hidden reasoning.

## Lifecycle
Proposed states: submitted, accepted, running, completed, failed, cancelled, expired. Define legal transitions, actor permissions, terminal immutability, cancellation races and partial results. A cancellation request is not proof an external side effect stopped. Nested delegation must attenuate authority and budget. Detect cycles and bound fan-out/depth. Persist state atomically where durable delivery is promised.

## Delivery
Specify at-most-once/at-least-once profiles, retry rules, idempotency keys, ordering scope, duplicate responses and crash recovery. Never promise exactly-once external effects without transactional evidence. Separate transport acknowledgment from task acceptance and completion. Bound queues, streams and retries; use explicit backpressure.

## Encodings and evolution
Compare compact text, structured semantic representation and canonical binary; preserve round-trip semantics. Negotiate supported versions, schemas, codecs and capabilities; reject downgrade and unknown critical semantics. Publish golden vectors and malformed vectors. Do not freeze experimental VAIL envelope as MAUMIS wire format. Stable versions require two independent implementations and compatibility tests.

## Illustrative task (not normative syntax)
    kind: task
    objective: validate artifact
    input: {artifact_ref: sha256:example}
    output_schema: validation-report/v1
    allowed_effects: []
    budget: {max_tokens: 1000, deadline_ms: 5000}
A receiver must obtain actual permissions from host policy, not these fields. Schema validity does not establish truth or trust.
