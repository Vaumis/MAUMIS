# RFC: time-bounded task admission grants

Status: experimental, pending review and CI evidence.

A trusted host grants a sender-to-recipient pair a bounded number of new task admissions. The default lifetime is one hour; an explicit lifetime must be positive and no longer than 24 hours. These are provisional implementation defaults, not protocol-wide constants. The process-local monotonic clock determines expiration; at the exact deadline admission fails closed. Expired grants are pruned on grant issuance. No incoming envelope can supply the clock or issue grants.

Revocation and expiration block new tasks, not lifecycle messages of previously admitted tasks. Existing lifecycle direction checks remain in force. Re-granting replaces the quota and lifetime explicitly. This is not an execution deadline or an authenticated capability token. No state persists across restart; a fresh gateway has no grants. Session replay protection remains process-local.

Alternatives considered: wall-clock expiry (subject to clock adjustments), unlimited default grants (unsafe by default), and signed portable capabilities (deferred pending threat model and interoperable format). No wire format changes.

Acceptance: test zero and excessive TTL, exact expiry boundary, no state mutation on rejected admission, explicit renewal, and completion of an existing task after expiry; run the workspace test suite. Host authorization and transport authentication remain integration requirements. Security review must cover clock behavior during suspension and future persisted state.

FA: مجوز پذیرش وظیفه زمان‌دار است؛ انقضا فقط پذیرش وظایف جدید را متوقف می‌کند. مهلت اجرای وظیفه و احراز هویت مستقل هنوز پیاده‌سازی نشده‌اند.
