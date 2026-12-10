# Roadmap and acceptance gates
Milestones are dependency-based, not delivery-date promises. Security work runs throughout.

- M0 Foundation: approved vision, threat model, governance, license decision, provenance, scoped RFCs and CI plan.
- M1 Deterministic core: bounded typed envelope, schema validation, canonical codec candidate, negative/golden vectors; independent of network and AI.
- M2 Session and policy: correlation, lifecycle, cancellation, durable replay, atomic quotas, capabilities, concurrency and crash tests.
- M3 Secure transport: authenticated local and network profiles, key management, version negotiation, isolation and adversarial tests.
- M4 Semantic language: typed contracts, artifacts, uncertainty, negotiation, delegation, diagnostic syntax and encoding experiments.
- M5 Interoperability: independent SDKs, local and hosted model adapters, MCP/A2A mappings and VAUIL integration; two independent implementations and offline conformance.
- M6 Performance and tooling: benchmark baselines, profiling, optimized codecs, CLI/inspectors, schema tools, packaging and developer documentation.
- M7 Pre-release: cross-platform CI, fuzzing, independent review, SBOM, signed artifacts, compatibility and migration guides, supported deployment profiles.
- M8 Stable: reviewed normative spec, versioning policy, independent implementations, reproducible evidence, no unresolved release-blocking security findings and owner approval.

Release gates apply to each claimed feature; experimental releases must be labeled and list limitations. Do not wait for all long-term features to publish reviewed experimental milestones. Prioritize correctness, security and interoperability over speculative optimization. No mandatory cloud or account. Mobile/web/edge profiles and native model training are later research.
