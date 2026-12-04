# E8: age 0.13 and the recovery escrow's recipients

## Technical notes

- age 0.13 gates `age::x25519` behind new `legacy` / `legacy-decrypt` features (default-on this release, expected off later). Both crates depend on `age` with `default-features = false`, so they need `features = ["legacy"]` to keep encrypting to classic recipients.
- `x25519::Recipient` is deprecated for encryption; confine `#[allow(deprecated)]` to the one place a classic recipient is parsed and used, not the module.
- `Recipients` in `commons-servers/src/recovery_vault.rs` parses each token as `age::pq::Recipient` or `age::x25519::Recipient` and refuses a mixed set at parse time, so both the jobs writer and private-server refuse to start on one. Fingerprints stay the public key strings; PQ ones are long (around 1,950 characters): the Recovery vault page shows them shortened to head and tail with a copy button (full key in the title), and classic keys in full as now.
- Tests and the e2e fixture generate or hard-code classic keys; move the round-trip tests to `age::pq::Identity::generate` and keep one classic case (encrypt to a fixed classic public key, decrypt with its fixed identity) so classic sets stay covered without the deprecated generator.
- Recovery vault page: show whether the configured set is post-quantum (status endpoint gains the kind; regenerate the private OpenAPI types). No self-alert: the rotation is done by hand.
- Recovery by bestool needs bestool 2.9.0 or later (J5: PQ decrypt and keygen); operators on an older bestool can't decrypt a PQ escrow.
- private-server keeps running on an unreadable list (as for a missing one), but keeps the parse error beside the state and the status endpoint reports it as `problem`, so the page says a mixed or malformed set is the trouble rather than "not set". The jobs writer refuses to start on one.
- Recipient parsing dispatches on the `age1pq1` prefix (bech32 data never holds a `1`), so a mistyped PQ key reports the PQ parser's error.
- Escrow versions written to a classic set stay readable only with that set's identities until their retention expires; rotating to PQ doesn't release the old identities.

## Checklist

- [x] age 0.13.0 with `legacy` in commons-servers and private-server (dev); algae-cli 1.2.0 so the tree has one age
- [x] `Recipients` holds one kind (`Keys::PostQuantum` / `Keys::Classic`), refuses a mixed set, reports `is_post_quantum`
- [x] Status endpoint gains `post_quantum` and `problem`; private OpenAPI document and types regenerated
- [x] Recovery vault page: kind chip beside Recipients, PQ keys by their ends with a copy button, the parse problem shown
- [x] `CopyButton` pulled out of `SnapshotId` and shared
- [x] Test harness takes recovery recipients (`run_with_recovery_recipients`), replacing `set_var` in the ceremony tests
- [x] Unit tests: PQ round-trip, classic round-trip on a fixed vector, mixed set refused; endpoint tests for both kinds
- [x] e2e fixture on a bestool-generated PQ key; e2e checks the chip, shortened key and copy button
