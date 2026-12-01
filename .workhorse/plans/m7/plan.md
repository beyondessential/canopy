# WAL archiving: Canopy's side

Builds the specs changed on this card: device backups (BAK), status reporting (STA), operator backup control (BKO) and the backup control plane (BKJ).
bestool's archiving and restore cards consume the device API built here, so that part lands first and its wire shape is the contract with them.

## Design notes

### Wire shape

All public API changes are additive (`just gen-openapi && just gen-api`).

- **Push:** an optional `wal_archives` list on the status push.
  Each entry carries `system_identifier` (string, since it is a u64 postgres prints in decimal), `base_backup_type`, `major_version`, `segment_size` (optional, default 16MiB), `state` (`not-ready` / `ready` / `waiting-restart` / `archiving`), `not_ready_reason`, and, while waiting or archiving, `timeline`, `written_lsn`, `writing_segment` (the WAL file name being written), `last_archived_segment` and `last_archived_at`.
  The field is read only from `alertd`, and leaving it out keeps the stored set unchanged.
- **Response:** `wal_archive`, a list of system identifiers to archive, sent only to `alertd` beside `backup_now`.
- **Credentials:** a separate `POST /wal-archive-credentials`, taking `type` (the base backup type), since adding a variant to the public `BackupPurpose` would break the published client's semver.
  Issuances record an internal `IssuancePurpose` (backup, restore, archive). Archive issuances are left out of the rotation interlock and run pairing, since a machine holds them continuously and no run is reported for them.
  Restore requests on `POST /backup-credentials` gain an optional `archive: { machine_id, system_identifier }`.
- **Target:** a new `GET /wal-archive-target` endpoint, taking an optional `machine_id` and `system_identifier` for a restore, and returning `storage`, `bucket`, `region` and `prefix` (`barman/<machine id>/`).
  It is a separate endpoint because the archive target carries no passphrase, and `BackupTarget` requires one.
- **Assumption about bestool:** it reports `writing_segment` beside the LSN, and `segment_size` when the cluster's is not the default, since consecutive segment numbers across a log boundary depend on it; it mints archive credentials from `/wal-archive-credentials`.

### Session policies

- The archive policy allows `PutObject`, `GetObject` and multipart upload on `barman/<machine id>/*`, and `ListBucket` conditioned on that prefix. It allows no delete.
- Archive restores allow `GetObject` on `barman/<machine id>/<system identifier>/*`, and `ListBucket` on that prefix.
- The backup and restore policies gain an explicit `Deny` on `barman/*` for object actions, and on `ListBucket` with an `s3:prefix` of `barman/*`.
  This matters when the group's kopia prefix is empty, which makes the kopia grant cover the whole bucket.
- The shared role is bucket-wide (`provision.rs`). An external group's own role may be limited to the kopia prefix, and archiving would then fail at upload. That is acceptable as a reported failure: the cluster stays behind and the stall check raises it.

### Storage

- `wal_archiving_switch`: one row per layer that is set, held to at most one of `group_id` and `machine_id` by `num_nonnulls`, with no row meaning the fleet default (off). Each row carries `enabled`, `set_by` and `set_at`.
  Keyed by machine id, so a machine setting follows the machine across a group move.
- `wal_archives`: one row per `(group_id, machine_id, system_identifier)`, holding:
  - what the cluster reported: base type, major version, state, reason, positions, `first_reported_at`, `last_reported_at`, `current`, `state_since` and `timelines_seen`;
  - the stall and due tracking described below;
  - the inspection results: `inspected_at`, `size_bytes`, and the newest segment and when it landed.
- `wal_archive_spans`: an inspection's inventory, stored as contiguous runs of segments, each `(archive_id, timeline, first_segment, last_segment, first_landed_at, last_landed_at)`, plus the history files' timelines on the archive.
  Spans rather than a row per segment keep a year of WAL small. Gaps are the spaces between spans on a timeline.
  Inspection lists the archive whole each time rather than incrementally: a year of WAL is a few hundred list pages, and a whole listing also sees what retention deleted.

### Stall and due tracking

Both are columns on `wal_archives`, updated on each push.

- **Stall:** `pending_segment` is the oldest completed segment not yet archived (the one after `last_archived_segment`, when it is before `writing_segment`), and `pending_since` is when it was first seen so.
  When `last_archived_segment` advances past it, the next pending segment, if there is one, is timed afresh.
  `stalled_since` is set once `pending_since` is more than 12 hours old, and cleared when nothing completed is pending.
  A busy server is always one segment behind, but that segment changes, so it never times out.
- **Due:** `base_due_since` is set to the event time when:
  - the cluster first reports archiving;
  - `stalled_since` is set;
  - a timeline is reported that is not in `timelines_seen`;
  - inspection finds a gap that no base backup follows.

  The base backup type is due while the latest success's anchor is older than `base_due_since`.
  While `stalled_since` is set, it is also due once its latest success is a day old.

### Schedule chains

- The archiving chain's layers are their own table, `backup_archiving_schedules` (one row per layer that is set), since the ordinary layers' tables also carry retention and capability defaults that have no archiving counterpart. `backup_schedule_history` gains a `chain` column, existing rows `ordinary`. A fleet archiving row absent for a type falls back to weekly.
- `ScheduleBook` loads both chains and the chain each machine follows (`machine_schedule_chain`), so `resolve` keeps its signature and every caller (scheduler, staleness, operator API, fleet query interface) is chain-aware without change. `resolve_chain` resolves a chain the machine is not following, for showing both.
  The took-effect moment is the later of the chain's own layer changes and when the machine last moved between chains.
- Which chain applies is decided in one place, from `wal_archives`. The archiving chain applies when the machine has at least one current archive with this base type, and every such archive is `archiving` and not stalled.
  A machine with two clusters on one base type therefore takes the more frequent ordinary schedule while either one lags.
- The chain and the moment a machine moved to it are recorded in `machine_schedule_chain`, refreshed on every push that reports archives and on a group move, so the staleness scan does not judge either chain against firings from before the move.

### An archive's base backups, by where replay starts

Canopy reads archives with the barman layer of `bestool-kopia` (feature `barman`, the WAL spec in bestool), the library bestool and pgro use too, rather than its own segment code.

- Its layout layer makes no requests: Canopy lists with its own S3 client (the maintenance role) and classifies keys with `classify`, so only full segments under a compression the library reads count.
- A base backup is a retained snapshot of the archive's base type from its machine whose tags (`pg-system-identifier`, `pg-timeline`, `pg-wal-start`, `pg-wal-segment-size`) name the archive's cluster. Inspection records the tags on `backup_repo_observed_snapshots`; kopia lists them as `tag:<name>`.
- Inspection runs `reachability` from the oldest full segment (for the archive's gaps) and from each base backup (for its recoverable range), to the latest timeline with that timeline's history file fetched and parsed. A base backup off the path to the latest timeline is followed to the end of its own timeline instead.
- The newest gap is uncovered unless some base backup's replay has no gaps and ends at the archive's end.
- The analysis is computed in the jobs, where the listing is in memory, and stored as JSON on `wal_archives.analysis`; the views and detections read it. The spans stay for the reconcile detection.
- Retention cuts at the segment holding the oldest kept base backup's start (by absolute segment number, whatever the timeline), and keeps history files from that base backup's timeline on.
- **Assumption about bestool:** its `postgresql` method writes the four tags on every base backup, beside `pg-version` and `pg-cluster`.

## Checklist

### Types and storage

- [x] Add `IssuancePurpose` (with `archive`) beside the public `BackupPurpose`, and an `ArchiveState` text enum, in `crates/commons-types/src/backup.rs`.
- [x] Add a WAL segment name type with parse, ordering (by timeline, then log, then seg) and successor, with unit tests. Segment names are 24 hex digits; history files are `<TLI>.history`.
- [x] `just migration wal_archiving`: create `wal_archiving_switch`, `wal_archives`, `wal_archive_spans`, `backup_archiving_schedules` and `machine_schedule_chain`, add `chain` to `backup_schedule_history`, and admit `archive` to the issuance purposes.
- [x] Database models in `crates/database/src/backup/wal.rs`:
  - [x] the switch: get and set per layer, and resolve with the layer it came from;
  - [x] archives: upsert from a push, the stall and due transitions, marking archives not current, and listing by machine and by group;
  - [x] spans: replace an archive's inventory on inspection;
  - [x] the analysis: gaps, base backups, recoverable ranges and the uncovered gap.
- [x] `named_clusters(machine)`: the clusters Canopy names to archive (switch on, base type an enabled capability, state not `not-ready`). The heartbeat, credential gate and UI all read it.
- [x] Audit: `WalArchivingSet` (retention Year); archive credentials and restores naming an archive record it in `BackupCredentialsIssued`'s `archive` detail.
- [x] Mark the previous group's archives not current when a machine moves group.

### Device API (public server)

- [x] `statuses.rs`: parse `wal_archives`, upsert only for `alertd`, and keep it out of status history detail; return `wal_archive` from `named_clusters`, only while the group's configuration is ready.
- [x] `backup.rs`: `archive_session_policy`, `archive_restore_session_policy`, and the `barman/` deny on `backup_session_policy` and `restore_session_policy`, with unit tests in the existing style.
- [x] `backup.rs` `credentials`: the archive purpose gate (the type is the base type of a named cluster), and a restore naming an archive (same group, any machine, window open, archive record exists).
- [x] `GET /wal-archive-target`, with its 409s matching the credential gates.
- [x] `POST /wal-archive-credentials` for archive credentials, leaving `BackupPurpose`, and so `/backup-progress`, `/backup-report` and the operator's one-off requests, unchanged.
- [x] ERRORS.md: no new error type (400 and 409 are existing ones).
- [x] `just gen-openapi && just gen-api`, and commit the document and the client.

### Scheduling

- [x] The archiving chain in `schedules.rs`: `ArchivingSchedule`, `set_archiving_schedule`/`clear_archiving_schedule`, `ScheduleBook` loading both chains and each machine's chain, and the history replay per chain.
- [x] `chain_for` and `MachineScheduleChain::refresh`, recording when a machine moves between chains.
- [x] `backups_due_now_for_machine` (`commons-servers/src/backup_jobs.rs`): the `base_due_since` and daily-while-stalled triggers, skipping manual-only types.
- [x] Staleness and `effective_interval_for_group` resolve through `ScheduleBook::resolve`, so they follow the applicable chain unchanged.
- [x] `canopy-mcp/src/machines.rs`: the resolved schedule now carries its `chain`.

### Jobs

- [x] WAL archive inspection in `crates/jobs/src/backup/wal.rs`:
  - [x] list `barman/<machine>/<sysid>/wals/` whole with a refreshing maintenance-role S3 client;
  - [x] fold the listing into spans, and record the newest segment and the size;
  - [x] run after each repository inspection, and daily for current archives between them, under the group's in-flight claim.
- [x] Set `base_due_since` when an archiving cluster's newest gap has no base backup after it.
- [x] Maintenance (`maintenance.rs`): after kopia maintenance, delete each archive's segments that landed before the oldest retained base backup's moment, and history files of timelines older than any kept. Delete an archive with no base backups left whole, with its record, unless its cluster is archiving to it (a first base backup still to come). Nothing is pruned before the group's repository has been inspected.
- [x] Detections in `database/src/backup/wal_detection.rs`, each a check with instances keyed by system identifier and labelled with the base type, at a warning ceiling with no escalation:
  - [x] `backup-wal-stalled` from `stalled_since`;
  - [x] `backup-wal-gap`, raised while no base backup follows the newest gap;
  - [x] `backup-wal-reconcile`, when the inspection taken since the last archived segment's report does not hold it;
  - [x] `backup-wal-pending`, for a covered cluster not ready or waiting for more than a day.
- [x] Register the four keys and their docs in `refs.rs`, filed per machine through the monitoring gate.
- [x] Escrow (`recovery_snapshot.rs`): version 6, with `wal_archiving_switch` and `backup_archiving_schedules`, and a test for them.

### Operator API and UI

- [x] `fns/wal_archiving.rs`:
  - [x] set and clear the switch at each layer, refusing a machine "on" when the machine reports no cluster able to archive;
  - [x] list each machine's archives with their state, positions, ranges, gaps, newest segment age and size, and why a current one is not named;
  - [x] list and edit each type's archiving schedule at each layer, with what a machine follows now.
- [x] `fns/backups.rs`: `schedule_history` takes a `chain`.
- [x] `just gen-openapi`, and add the re-exports in `types.ts`.
- [x] `WalArchiving.tsx`, placed on `BackupDefaults.tsx` (fleet switch and archiving schedules), `BackupPanel.tsx` (group switch, each machine's switch and archives, group archiving schedules) and `MachineBackupSection.tsx` (machine switch, archives and archiving schedule overrides).
- [x] `EffectiveScheduleLine` marks a schedule from the archiving chain.

### Tests

- [x] Public server (`tests/it/wal_archiving.rs`):
  - [x] the push upserts only from `alertd`, and leaving the field out keeps the set;
  - [x] `wal_archive` is named or not across switch, capability and state;
  - [x] archive credentials and the target endpoint's gates;
  - [x] a restore naming another machine's archive in the group, and one in another group refused.
- [x] Database (`tests/it/wal_archives.rs`):
  - [x] the stall timing, including the busy-server case (unit tests on `advance`);
  - [x] `base_due_since` triggers (unit tests on `advance`);
  - [x] chain selection and when the machine moved between chains;
  - [x] each detection raised and cleared.
- [x] Jobs: folding a listing into spans and the retention cut-off; ranges across gaps and timelines are unit-tested in the database crate.
- [x] e2e (`private-web/e2e/wal-archiving.spec.ts`): the switch at each layer with its refusal, the archiving schedule editor, and the archive display, with seed helpers for `wal_archives` and spans.

### Rework onto the shared library

- [ ] `bestool-kopia` 0.5.6 with `barman` in the workspace; drop `commons_types::backup::wal` for the library's names and sizes in the push parsing, stall tracking and reconcile.
- [ ] Migration: the four tag columns on `backup_repo_observed_snapshots`, and `analysis` on `wal_archives`.
- [ ] Jobs: read the tags off kopia's manifests into the inventory.
- [ ] `database::backup::wal`: `BaseBackup` loading from the tagged snapshots, `analyse` over a classified listing with `reachability`, the stored analysis on `ArchiveView`, and retention's cut-off.
- [ ] Jobs: list and classify, fetch the latest timeline's history, fold spans, store the analysis, and prune by position.
- [ ] Views: gaps keyed by their first missing segment.
- [ ] Tests: analysis and retention unit tests over listings with gaps, timeline switches, partial segments and unsupported compressions; the database, public-server and e2e tests on the new shapes.

