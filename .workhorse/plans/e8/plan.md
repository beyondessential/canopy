# E8: age 0.13 and the recovery escrow's recipients

## Technical notes

- age 0.13 gates `age::x25519` behind new `legacy` / `legacy-decrypt` features (default-on this release, expected off later). Both crates depend on `age` with `default-features = false`, so they need `features = ["legacy"]` to keep encrypting to classic recipients.
- `x25519::Recipient` is deprecated for encryption; confine `#[allow(deprecated)]` to the one place a classic recipient is parsed and used, not the module.
- `Recipients` in `commons-servers/src/recovery_vault.rs` parses each token as `age::pq::Recipient` or `age::x25519::Recipient` and refuses a mixed set at parse time, so both the jobs writer and private-server refuse to start on one. Fingerprints stay the public key strings; PQ ones are long (around 1,950 characters): the Recovery vault page shows them shortened to head and tail with a copy button (full key in the title), and classic keys in full as now.
- Tests and the e2e fixture generate or hard-code classic keys; move the round-trip tests to `age::pq::Identity::generate` and keep one classic case (encrypt to a fixed classic public key, decrypt with its fixed identity) so classic sets stay covered without the deprecated generator.
- Recovery vault page: show whether the configured set is post-quantum (status endpoint gains the kind; regenerate the private OpenAPI types). No self-alert: the rotation is done by hand.
- Recovery by bestool depends on bestool's J5 (PQ decrypt and keygen); the ops runbook needs a bestool release with it before a PQ set is configured.
- Escrow versions written to a classic set stay readable only with that set's identities until their retention expires; rotating to PQ doesn't release the old identities.
