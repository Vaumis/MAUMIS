# Research and benchmark protocol
No performance or token advantage has yet been established.

Compare equivalent semantic tasks against JSON, compact text, structured model outputs and relevant existing agent protocols under equivalent security and delivery semantics. Include simple delegation, multi-step collaboration, clarification, artifact exchange, tool proposals, failures and adversarial workloads.

Measure separately: input/output tokens using each actual tokenizer, total tokens including adapter prompts/retries/repairs, wire bytes, task success and schema validity, factual/contract accuracy, end-to-end and codec latency (p50/p95/p99), throughput, CPU, peak RSS, allocations, energy where measurable, cost and failure recovery. Include security overhead, cold/warm runs and concurrency. Binary byte reduction is not token reduction.

Pre-register workload, baseline versions, model settings, seeds where available, hardware, OS, network conditions, sample size and acceptance criteria. Use paired tasks and independent evaluation; report uncertainty, failures and regressions, not only favorable cases. Publish sanitized fixtures, scripts and raw results. Avoid private data and paid-provider assumptions. Compare offline and hosted profiles separately.

Research gates: canonical encoding round-trip; independent implementation agreement; semantic preservation; resource limits; adversarial robustness; then measured optimization. No universal fastest/most secure claim. Set quantitative targets after baseline measurements and owner review.
