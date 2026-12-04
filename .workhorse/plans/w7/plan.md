# Canopy keys for encrypted WAL archives

Canopy's side of WAL archive encryption: one age identity per base backup run, minted with the run's backup credentials, handed to a restore that names the base backup's snapshot, and deleted as retention lets the base archive go.
The behaviour is in [BAK](../../specs/public-server/backup.md#base-keys), [BKJ](../../specs/jobs/backup.md) and [BKO](../../specs/private-server/backup.md); this plan is the build order.

The design is on bestool card L4's plan (the card there still calls it a group key with rotation; the specs here supersede that shape).
The device side is bestool's, and this card cannot build or test it, so everything is exercised from Canopy with a stand-in writer.

## Technical notes

- **A base key is a row plus a secret.** A new table `wal_base_keys` holds `run_id` (primary key), `group_id`, `archive_id` (references `wal_archives`, `ON DELETE CASCADE`), `recipient` (public, so it is safe in the database and an idempotent re-issue needs no secret read), `secret_ref` and `minted_at`. The identity lives only in the secret store.
- **Secret layout.** One Secret per archive, named from the archive id, holding one key per run id (the identity string). `BackupSecrets::put_secret_key` and `forget_secret_key` already exist for this, and deleting an archive whole deletes the Secret. One Secret per key would be thousands over a fleet's life; one per group would be the unit of deletion's wrong grain.
- **Minting is an effect outside Canopy's records**, so it follows the audit rule for those: `commit_ahead`, then write the secret, then insert the row and settle in the transaction. Minting is idempotent per run: the row's primary key decides, and a request that loses a race reads the winner's recipient. A secret written for a row that lost the race is forgotten.
- **No crypto of Canopy's own beyond keygen.** `age` is already a dependency of `commons-servers` (`recovery_vault.rs`), so keygen is `age::x25519::Identity::generate()`. The checksum derivation is the agent's and the library's; Canopy only needs it where it verifies a read, and gets that from the library (below). Canopy writes no archive object.
- **The oldest retained base backup's key decides deletion.** `BaseBackup` gains `run_id: Option<Uuid>` (the run whose `snapshot_id` names the snapshot, which `base_backups` already joins through `backup_runs`). A key is deleted when its `minted_at` is before the `minted_at` of the key of the oldest retained base backup's run. Where the oldest retained base backup has no key (nothing minted for it), nothing is deleted. Comparing against the base's own key, not its snapshot moment, is what keeps the oldest base's own key, which was minted before its moment.
- **Reading goes through the library.** `bestool-kopia` 0.8.0 (feature `barman`) takes identities and verifies the keyed checksum in its `fetch`, and classifies only objects in the `.zst.age` format. Inspection builds a library `Client` per archive (the group's maintenance role, refreshed ahead of expiry), reads the archive's identities from its base keys, and reads the latest timeline's history file with `fetch` into a temporary directory. The listing stays Canopy's own S3 listing, classified by the library's layout.
- **The history file's size cap is the library's.** `fetch` takes a limit on the decompressed size, stops writing past it and reports `OverLimit`, so a crafted object that decompresses without bound fills nothing. Canopy passes 1 MiB, and also skips the request where the listing already shows the stored object past it.
- **API compatibility.** Every new request and response member is optional (`system_identifier`, `archive.snapshot_id`, `Recipient`, `Identity`), so `just gen-openapi && just gen-api` gives a semver-compatible client. Run `cargo-semver-checks` through the repo's recipe to confirm.

## Checklist

### Specs

- [x] Specs written: BAK (base keys, archive encryption, restore identity, failure contract), BKJ (key retention, inspection, reconcile exemption, escrow), BKO (decommission)

### Database

- [x] `just migration wal_base_keys`: the `wal_base_keys` table above, with an index on `archive_id` and `ON DELETE CASCADE` from the archive
- [x] `database::backup::wal_keys` model: `BaseKey::find_for_run`, `mint` (insert, losing a race returns the existing row), `for_archive`, `for_group`, `delete`, and the key of the base backup named by a snapshot id (joins `backup_runs.snapshot_id`)
- [x] `BaseBackup.run_id` populated in `base_backups` (`crates/database/src/backup/wal.rs`), carried through its tests
- [x] A pure `expired_keys(keys, bases)` beside `expired` in `jobs/src/backup/wal.rs`, holding the retention rule above, including "no retained base: none", "oldest base has no key: none" and a run that produced no base
- [x] Audit actions in the `actions!` catalogue (`crates/database/src/audit.rs`): `BaseKeyMinted` (records `group`, `machine`; detail `run_id`, `system_identifier`) and `BaseKeyIssued` for an identity handed to a restore (records `group`, `machine`; detail `snapshot_id`, `archive`). Neither detail carries key material. Update `.workhorse/specs/platform/audit-log.md` if it lists actions

### Secret store

- [x] `BackupSecrets` methods for a base key's identity: write under the archive's Secret (creating it on first use), read, forget one, delete the archive's Secret, each mapped to `AppError::Upstream` like the passphrase ones. In-memory variant for tests

### Public server (`crates/public-server/src/backup.rs`)

- [x] `BackupCredentialsArgs.system_identifier: Option<String>` and `ArchiveRef.snapshot_id: Option<String>`, documented as optional; `Recipient` and `Identity` as optional members on the credentials response (a distinct response type that flattens `CredentialProcessOutput`, so the AWS `credential_process` members are untouched)
- [x] Refusals for `system_identifier`: 400 without `run_id`, 400 on a `restore`, no refusal where the machine has no archive on record for that identifier and type, which gets credentials and no `Recipient`; 409 for a run whose key is for another cluster
- [x] Mint on a `backup` credentials request that names `run_id` and `system_identifier`: look up the archive, mint or re-read, return `Recipient`. Mint before the STS call, so a failure to mint issues nothing
- [x] `archive.snapshot_id` on a `restore`: refuse (409) a snapshot that is not a base backup of the named archive or is matched to no run; return the identity of that run's key in `Identity`, and no other; record `BaseKeyIssued`. Without `snapshot_id`, return no identity
- [x] `routes!` audit clause for `credentials` now also declares `BaseKeyMinted` and `BaseKeyIssued`; handler uses `commit_ahead` for the mint per the repository rule
- [x] ERRORS.md entries: none needed, the refusals use existing `Conflict` and bad-request variants
- [x] `just gen-openapi && just gen-api`; commit the document and the regenerated `crates/canopy-api/`

### Jobs (`crates/jobs/src/backup/`)

- [x] Maintenance: after `expired` deletes objects in `prune_archive`, delete keys per `expired_keys` (rows and secret entries), objects first; a key whose secret entry is already gone is not an error
- [x] Whole-archive deletion (`Disposal::DeleteWhole`): delete objects, then the archive's keys and its Secret, then `WalArchive::delete`
- [x] `wal-reconcile` ignores segments before the replay start of the archive's oldest retained base backup, and an archive with no retained base backup (`database/src/backup/wal_detection.rs` and the analysis in `wal.rs` it reads)
- [x] Recovery escrow (`recovery_snapshot.rs`): carry every base key, identity included, with archive and run id, held in `SecretString` like the passphrase; an identity that cannot be read is listed in the snapshot's "left out" as the other unreadable secrets are
- [x] Inspection (the library release is 0.8.0): bump `bestool-kopia`, give the reader the archive's identities, treat an object no identity opens or whose checksum fails as unreadable. Canopy reads only the latest timeline's history file, so the one object it can treat so is that; segments are counted from the listing. No new check, and none defaults to Failed

### Private server

- [x] Decommission (`crates/database/src/backups.rs` config delete and its private-server caller): delete every base key's secret alongside the passphrase, and again on a repeat decommission (idempotent: nothing left is not an error)

### Tests

Written to the `write-good-tests` skill's rules; each cites its spec.

- [x] Database: `mint` is idempotent per run and survives a race; `BaseKey` for a snapshot id resolves through the run; deleting an archive cascades its keys
- [x] Unit: `expired_keys` table-driven across the cases above
- [x] Unit: `fold_listing`/reconcile exemption for segments before the oldest retained base's replay start
- [x] `crates/public-server/tests/it/backup.rs`: recipient returned and stable across two requests; no identity ever returned to a `backup` request; each refusal (no `run_id`, on a restore, a run keyed for another cluster; no archive on record is answered without a recipient; snapshot not a base backup, snapshot matched to no run); restore with `snapshot_id` gets exactly one identity, and that identity matches the stored recipient (age round trip); a restore without `snapshot_id` gets none; both audit records exist and contain no key material
- [x] Jobs: maintenance deletes a key only once the oldest retained base started after it and only after objects are gone; a run with no base is covered; whole-archive deletion order; decommission deletes the keys; escrow carries them and reports an unreadable one
- [x] A stand-in writer in test support that encrypts to a minted recipient with the pinned checksum construction (its own HKDF, HMAC and age, not the library's), served by a loopback store, and reader tests that Canopy's reading of it succeeds, fails on a missing or wrong checksum, and treats an unopenable object as unreadable

### Finish

- [x] `just check`, `cargo fmt`, `just check-specs`, `just check-generated`, targeted `just test -p <crate> <filter>` for each crate touched
- [x] Set the card's PR title to the repository's convention
- [ ] Delete this plan in an `unplan:` commit once shipped

## Explicitly rejected

- A per-group key, rotation, or a key id other than the checksum key id
- A separate checksum secret handed to machine agents
- Backfilling keys for existing configurations (nothing has shipped that writes or enables archives)
- Handing a restore the identities of later bases (a restore past the base archive takes the later snapshot)
