# WAL archiving: Canopy's side

Builds the specs changed on this card: device backups (BAK), status reporting (STA), operator backup control (BKO) and the backup control plane (BKJ).
bestool's archiving and restore cards consume the device API built here, so that part lands first and its wire shape is the contract with them.

## Design notes

### Wire shape

All public API changes are additive (`just gen-openapi && just gen-api`).

- **Push:** an optional `wal_archives` list on the status push.
  Each entry carries `system_identifier` (string, since it is a u64 postgres prints in decimal), `base_backup_type`, `major_version`, `state` (`not-ready` / `ready` / `waiting-restart` / `archiving`), `not_ready_reason`, and, while waiting or archiving, `timeline`, `written_lsn`, `writing_segment` (the WAL file name being written), `last_archived_segment` and `last_archived_at`.
  The field is read only from `alertd`, and leaving it out keeps the stored set unchanged.
- **Response:** `wal_archive`, a list of system identifiers to archive, sent only to `alertd` beside `backup_now`.
- **Credentials:** `BackupPurpose::Archive = "archive"`, with `type` naming the base backup type.
  Restore requests gain an optional `archive: { machine_id, system_identifier }`.
- **Target:** a new `GET /wal-archive-target` endpoint, taking an optional `machine_id` and `system_identifier` for a restore, and returning `storage`, `bucket`, `region` and `prefix` (`barman/<machine id>/`).
  It is a separate endpoint because the archive target carries no passphrase, and `BackupTarget` requires one.
- **Assumption about bestool:** it reports `writing_segment` beside the LSN, so Canopy needs no WAL segment size to work out segment numbers.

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
- `wal_archive_spans`: an inspection's inventory, stored as contiguous runs of segments, each `(archive_id, timeline, first_segment, last_segment, first_landed_at, last_landed_at)`, plus the history files.
  Spans rather than a row per segment keep a year of WAL small. Gaps are the spaces between spans on a timeline.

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

- Add a `chain` column (`ordinary` / `archiving`) to `backup_type_defaults`, `server_group_backup_schedule`, `machine_backup_schedule` and `backup_schedule_history`, and add it to each primary key.
  Existing rows become `ordinary`. A fleet archiving row absent for a type falls back to weekly.
- `ScheduleBook::resolve` takes the chain, and its history replay is per chain.
  The took-effect moment is the later of the chain's own layer changes and when the machine last moved between chains.
- Which chain applies is decided in one place, from `wal_archives`. The archiving chain applies when the machine has at least one current archive with this base type, and every such archive is `archiving` and not stalled.
  A machine with two clusters on one base type therefore takes the more frequent ordinary schedule while either one lags.
- The moment a machine moves between chains is recorded as `chain_since`, per `(machine, type)`, so the staleness scan does not judge either chain against firings from before the move.

### An archive's base backups

These are the retained snapshots in `backup_repo_observed_snapshots` whose source maps to the archive's machine and base type (via `backup_repo_snapshots`), and whose snapshot moment is at or after the archive's earliest held segment.
The snapshot moment is the matched run's reported moment where there is one, and the snapshot's own time otherwise.
Recoverable ranges run from each base backup's moment to the first gap after it on its timeline, merged, and ending at the newest segment.

## Checklist

### Types and storage

- [ ] Add `Archive` to `BackupPurpose`, and an `ArchiveState` text enum, in `crates/commons-types/src/backup.rs`.
- [ ] Add a WAL segment name type with parse, ordering (by timeline, then log, then seg) and successor, with unit tests. Segment names are 24 hex digits; history files are `<TLI>.history`.
- [ ] `just migration wal_archiving`: create `wal_archiving_switch`, `wal_archives` and `wal_archive_spans`, and add the `chain` column and primary keys on the four schedule tables.
- [ ] Database models in `crates/database/src/backup/wal.rs`:
  - [ ] the switch: get and set per layer, and resolve with the layer it came from;
  - [ ] archives: upsert from a push, the stall and due transitions, marking archives not current, and listing by machine and by group;
  - [ ] spans: replace an archive's inventory on inspection.
- [ ] `named_clusters(machine)`: the clusters Canopy names to archive (switch on, base type an enabled capability, state not `not-ready`). The heartbeat, credential gate and UI all read it.
- [ ] Audit actions in `crates/database/src/audit.rs`: `WalArchivingSet` (layer, enabled, retention Year), and `ArchiveCredentialsIssued` (Routine). Restores naming an archive record it in `RestoreCredentialsIssued`'s detail.
- [ ] Mark the previous group's archives not current when a machine moves group.

### Device API (public server)

- [ ] `statuses.rs`: parse `wal_archives`, upsert only for `alertd`, and keep it out of status history detail; return `wal_archive` from `named_clusters`.
- [ ] `backup.rs`: `archive_session_policy`, `archive_restore_session_policy`, and the `barman/` deny on `backup_session_policy` and `restore_session_policy`, with unit tests in the existing style.
- [ ] `backup.rs` `credentials`: the archive purpose gate (the type is the base type of a named cluster), and a restore naming an archive (same group, any machine, window open, archive record exists).
- [ ] `GET /wal-archive-target`, with its 409s matching the credential gates.
- [ ] Update ERRORS.md if a new error type is needed.
- [ ] `just gen-openapi && just gen-api`, and commit the document and the client.

### Scheduling

- [ ] Add `chain` to `schedules.rs`: `ScheduleBook::load`/`resolve`, the history replay, `set_*_schedule`/`clear_*_schedule`, and `upsert_default`.
- [ ] Add a `chain_for(machine, type)` helper reading `wal_archives`, and record `chain_since`.
- [ ] `backups_due_now_for_machine` (`commons-servers/src/backup_jobs.rs`): resolve the applicable chain, and add the `base_due_since` and daily-while-stalled triggers, skipping manual-only types.
- [ ] Staleness (`database/src/backup/staleness.rs`): judge against the applicable chain, with `chain_since` folded into the took-effect moment.
- [ ] `effective_interval_for_group` (inspection cadence) considers both chains.
- [ ] `canopy-mcp/src/machines.rs`: report which chain applies beside the resolved schedule.

### Jobs

- [ ] WAL archive inspection in `crates/jobs/src/backup/wal_inspection.rs`:
  - [ ] list `barman/<machine>/<sysid>/wals/` with the maintenance role's S3 client (as `storageconfig.rs` builds one), using `StartAfter` from the last key seen so a run lists only what is new;
  - [ ] fold the listing into spans, and record the newest segment and the size;
  - [ ] run on the inspection cadence and after a base backup lands, under the group's in-flight claim.
- [ ] Derive base backups and recoverable ranges, and set `base_due_since` when a gap has no base backup after it.
- [ ] Maintenance (`maintenance.rs`): after kopia retention, delete each archive's segments and history files before the oldest retained base backup's moment. Delete an archive with no base backups left whole, with its record.
- [ ] Detections in a new `database/src/backup/wal_detection.rs`, each a check with instances keyed by system identifier and labelled with the base type, at a warning ceiling with no escalation:
  - [ ] `backup-wal-stalled` from `stalled_since`, left alone for a machine past staleness;
  - [ ] `backup-wal-gap`, raised while no base backup follows the newest gap;
  - [ ] `backup-wal-reconcile`, when `last_archived_segment` is reported before the latest inspection and the inspection does not hold it;
  - [ ] `backup-wal-pending`, for a covered cluster not ready or waiting for more than a day.
- [ ] Register the four keys and their docs in `refs.rs`, and file them per machine through the monitoring gate as the other per-machine signals do.
- [ ] Escrow (`recovery_snapshot.rs`): bump the snapshot version, and add `wal_archiving_switch` and the archiving-chain schedule rows, with the existing every-layer test extended.

### Operator API and UI

- [ ] `fns/backups.rs`:
  - [ ] set and clear the switch at each layer, refusing a machine "on" when the machine reports no cluster able to archive;
  - [ ] list archives with their state, positions, ranges, gaps, newest segment age and size;
  - [ ] carry `chain` through the schedule endpoints and `schedule_preview`.
- [ ] `just gen-openapi`, and add the re-exports in `types.ts`.
- [ ] `BackupDefaults.tsx`: the fleet switch, and the archiving schedule beside each type's default.
- [ ] `BackupPanel.tsx`: the group switch, each machine's switch and archives beside its participation, and the archiving schedule beside the ordinary one, each showing which chain applies.
- [ ] `MachineBackupSection.tsx` / `MachineScheduleControl.tsx`: the machine switch, archive state with not-ready reasons, and the archiving schedule override.
- [ ] Archive display: ranges and window, gaps, time since the newest segment, size, and the current timeline and positions.

### Tests

- [ ] Public server (`tests/it/`):
  - [ ] the push upserts only from `alertd`, and leaving the field out keeps the set;
  - [ ] `wal_archive` is named or not across switch, capability and state;
  - [ ] archive credentials and the target endpoint's gates;
  - [ ] a restore naming another machine's archive in the group, and one in another group refused.
- [ ] Database (`tests/it/backup_detection.rs` and a new `wal_archives.rs`):
  - [ ] the stall timing, including the busy-server case;
  - [ ] `base_due_since` triggers;
  - [ ] chain selection and `chain_since`;
  - [ ] each detection raised and cleared.
- [ ] Jobs: folding a listing into spans, ranges across gaps and timelines, and the retention cut-off.
- [ ] e2e (`private-web/e2e/backup-schedules.spec.ts`, `backups.spec.ts`): the switch at each layer with its refusal, the archiving schedule editor, and the archive display, with seed helpers for `wal_archives` and spans.
