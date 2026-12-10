# Interoperability and AI integration
Status: proposed.
MAUMIS must be usable from any language capable of implementing its published specification. Prioritize Rust, Python, JavaScript/TypeScript, C/C++ and VAUIL; later Go, Java, .NET, Swift and others according to demand. Publish schemas, golden vectors, versioned SDKs and compatibility matrices. No language-specific object layout in the wire contract.

## Model adapters
Local and hosted models receive translated semantic inputs through their supported interfaces. Validate outputs into typed objects; report unsupported features explicitly. Native model training or tokenizer integration is optional research, not a prerequisite. Do not assume a model understands binary messages. Compare text translation, constrained structured generation and native semantic support separately.

## Existing protocols
MCP and A2A bridges are optional, version-specific mappings. Document direction, supported capabilities, authentication, schema mapping, error and cancellation semantics, and any loss. Never bypass upstream permissions or silently map unsupported semantics. Use official specifications at implementation time and record versions. HTTP, IPC and other transports are profiles, not the semantic language itself.

## VAUIL
Native syntax/SDK and typed effects should expose MAUMIS contracts without embedding provider assumptions. MAUMIS remains independently buildable and usable without VAUIL or VAUMIS accounts. Coordinate changes via versioned contracts, cross-repository issues and conformance vectors. Do not remove VAUIL prototype until migration and compatibility are reviewed.

## Acceptance
Two independently implemented adapters, ideally different languages and model providers, exchange task/result, handle errors/cancellation/replay and reject malformed/unauthorized requests. Offline local test mandatory. Publish compatibility scope and unsupported features.
