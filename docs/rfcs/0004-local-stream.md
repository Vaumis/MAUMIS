# RFC: bounded local stream framing

Status: experimental; framing baseline passed Core CI run 49030997147. Local process supervision is extended by [RFC 0006](0006-local-supervision.md); review remains pending.

A frame consists of an unsigned 32-bit big-endian byte length followed by exactly one existing encoded envelope. The permitted length is 18 through 66063 bytes inclusive. The reader checks the length before allocating; EOF before any prefix byte is clean EOF, while a partial prefix/body or malformed envelope is an error. On read/write errors discard the stream. No resynchronization is specified. The framing preserves the legacy experimental VAIL envelope unchanged.

The offline demonstration uses a parent process and a child of the same executable with dedicated stdin/stdout pipes, fixed route identities, and a deterministic task handler. The host checks both directions through the strict gateway and requires exactly one result and successful process exit. No model/API/cloud calls are made. Run from the workspace root: `cargo run -p maumis-core --bin maumis-offline`. Expected stdout: `offline transport received`. Run the full tests with `cargo test --workspace --locked`.

Alternatives: unbounded delimiter framing risks uncontrolled allocation and ambiguous boundaries; network listeners need a reviewed identity/transport security design. Local pipes avoid opening a network port. No actual model execution, cryptographic authentication, token budget enforcement, encryption, or durable transaction semantics are provided by this demo. RFC 0006 adds a limited host-owned wall-duration deadline, not general execution isolation. Untrusted peers must not use it as an authentication boundary. A production adapter must enforce I/O deadlines, authentication, process supervision, tenant isolation, and backpressure.

Acceptance: frame roundtrip, concatenated frames, clean EOF, truncated prefix/body, oversized length, invalid envelope, and actual local child-process exchange in cross-platform CI. Normative wire protocol remains unsettled.
