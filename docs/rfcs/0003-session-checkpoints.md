# RFC: session checkpoints

Status: experimental; pending review and CI.

Version 1 checkpoints begin with MMSC followed by byte 1, big-endian u16 replay count, sorted length-prefixed replay identifiers, big-endian u16 task count, then sorted task records (id, sender, recipient, state byte 0 pending / 1 completed / 2 cancelled / 3 failed). Identifiers use a u8 length and existing ASCII identifier validation. Counts are bounded at 4096. Duplicate or unsorted identifiers, missing task ids, inconsistent terminal counts, unknown states, oversized or trailing bytes fail closed. No payloads or admission grants are retained.

Restore is exclusively for host-authenticated, fresh, tenant-bound checkpoints. This codec does not provide authentication, encryption, durability, rollback protection or atomic persistence. A stale but structurally valid checkpoint may allow replay. The host must prevent these risks before deploying a persistence adapter. Restore does not reissue grants. Pending tasks may finish with authenticated principals and correct lifecycle direction, but no new task is admitted without a new grant.

Alternatives: replaying a complete message journal exposes more sensitive payload data; persisting monotonic deadlines is unsafe across restarts. A minimal metadata checkpoint is preferred for the prototype. Future transactional journal/storage adapter must bind state and acknowledged admissions atomically, prevent rollback and concurrent writers, and enforce tenant isolation. No wire protocol change.

Acceptance: canonical round trip, truncated and malformed inputs rejected, replay ids and terminal states retained, no implicit grant restoration, pending task completion after restore. Full workspace CI and independent review remain required.
