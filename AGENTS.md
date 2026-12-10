# Development and coordination rules
Read README, vision, architecture, protocol, security, roadmap and provenance before work. Treat GitHub as source of truth; conversations are not synchronized automatically.

Use scoped branches and reviewed pull requests after initial documentation bootstrap. Inspect existing branches/issues and avoid overlapping changes. Record decisions in RFCs with status, alternatives, threat implications, compatibility, tests and acceptance criteria. Do not merge unreviewed work into protected main; do not claim branch protection is configured without checking. Owner approves material scope, licensing and stable releases.

For each change: specify behavior, implement minimal coherent slice, add positive/negative tests, run available tests, report exact commands/results and blockers, inspect diff, open PR. Never fabricate CI results, security guarantees or performance measurements. AI and human contributions face identical review. No secrets, private infrastructure, customer data or hidden reasoning in public artifacts.

Coordinate VAUIL integration via cross-linked issues/PRs and versioned contracts. MAUMIS owns its protocol; VAUIL owns compiler/runtime integration. Do not modify another repository without scoped authorization and review. Keep MAUMID separate. English normative docs and Persian summaries are proposed documentation policy.

Use least-privilege credentials, reviewed dependencies, secure CI, responsible disclosure and explicit approvals for sensitive effects. Do not execute untrusted model output. Release only tested artifacts with known limitations and rollback guidance. Maintain a handoff note with current commit, open PRs, decisions, blockers and next steps.
