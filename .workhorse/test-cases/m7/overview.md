# WAL archiving: test cases

Scenarios showing Canopy's side of continuous WAL archiving works.
Ticked cases are covered by automated tests; the unticked ones need a real bucket and a device running bestool's archiving, or are not yet covered.

## Reports and enabling

- [x] alertd pushes a cluster in `wal_archives`: Canopy records it, and a push leaving the field out keeps it (verifies spec: BAK, STA)
- [x] A push with an empty list marks the machine's archives no longer reported (verifies spec: BAK)
- [x] Another source pushing `wal_archives` records nothing and is named nothing (verifies spec: STA)
- [x] A malformed list (a non-decimal system identifier, one named twice, an unreadable segment name, a segment size postgres does not use) is refused with a 400, while a cluster carrying a field Canopy does not know is recorded (verifies spec: BAK)
- [x] With the switch off, the base type disabled, the cluster not ready, or the group's configuration not ready, the response names nothing; switched on with the type enabled, a ready, waiting or archiving cluster is named (verifies spec: BAK)
- [x] A machine's own "off" wins over its group's "on" (verifies spec: BKO)

## Destinations and credentials

- [x] `GET /wal-archive-target` gives the group's bucket and `barman/<machine id>/`, and is a conflict while nothing is named (verifies spec: BAK)
- [x] A restore naming another machine's archive in the group gets that machine's prefix while the restore window is open, and a conflict while it is shut or for an archive in another group (verifies spec: BAK)
- [x] `POST /wal-archive-credentials` is a conflict until a cluster of that base type is named, and its policy reaches only the machine's destination, with no delete (verifies spec: BAK)
- [x] Archive issuances are recorded as archive and do not hold a repository rotation back (verifies spec: BAK)
- [x] A restore naming an archive gets read-only credentials for that archive alone, and a backup naming one is refused (verifies spec: BAK)
- [x] The kopia backup and restore policies deny `barman/` (verifies spec: BAK)
- [ ] With real AWS credentials from each endpoint: archive credentials can put and read under the machine's destination but not delete or reach another machine's, and kopia backup credentials cannot list or read `barman/` even with an empty kopia prefix (verifies spec: BAK)

## Cadence

- [x] A machine whose clusters of a type are all archiving follows the archiving chain, weekly by default, from when it started; a group override applies (verifies spec: BKO)
- [x] A stall moves the machine back to the ordinary chain, and catching up returns it, each move counting as the schedule taking effect (verifies spec: BKO)
- [x] Two clusters on one base type keep the ordinary chain while either is not archiving (verifies spec: BKO)
- [x] A machine moved to another group leaves its archives and the archiving chain behind (verifies spec: BAK, BKO)
- [x] An event since the latest success (archiving starting, a stall, a new timeline, an uncovered gap) makes the base type due; a stall keeps it due daily (verifies spec: BKO)
- [x] A machine moved onto the archiving chain is not raised stale for firings of the ordinary schedule from before the move: the move counts as the schedule taking effect, and the scan ignores firings before that (verifies spec: BKJ)

## Inspection, retention and detection

- [x] A listing folds into runs of full segments; a partial segment, one under an unreadable compression, a backup history file and a foreign object never count as held (verifies spec: BKJ)
- [x] A base backup's snapshot tags give where replay from it starts, and a snapshot missing any of the four, or with one that does not read, is no base backup (verifies spec: BAK)
- [x] An archive's base backups are its machine's snapshots of its base type tagged for its cluster, not another cluster's, type's or machine's (verifies spec: BKJ)
- [x] Replay follows a promotion onto the new timeline without reporting a gap, and segments missing before a switch are a gap (verifies spec: BKJ)
- [x] A base backup recovers to the first gap after it, one after the gap covers it, and one whose start is missing recovers nowhere (verifies spec: BKJ)
- [x] Retention cuts at the segment holding the oldest base backup's start, deleting late-uploaded older WAL and earlier timelines' history, and never a foreign object or anything without a base backup (verifies spec: BKJ)
- [x] A pushed segment size that is not a WAL segment size is refused (verifies spec: BAK)
- [x] A stall is raised as a warning that does not escalate, and clears on catching up (verifies spec: BKJ)
- [x] An inspection finding a gap no base backup follows raises the gap, and one missing the segment reported archived raises the reconcile; both clear when the archive is whole (verifies spec: BKJ)
- [x] A cluster switched on but not ready for over a day is raised as pending, and clears when ready (verifies spec: BKJ)
- [x] Findings clear when a machine's archive is no longer reported (verifies spec: BKJ)
- [x] The recovery snapshot carries the switch and the archiving schedules (verifies spec: BKJ)
- [ ] Against a real bucket with a device archiving through bestool: inspection after a repository inspection records the archive's runs, size, newest segment and analysis, reads the latest timeline's history file, and the daily inspection runs between them (verifies spec: BKJ)
- [ ] A group whose repository inspection keeps failing still has its archives inspected daily, and one archive failing to list leaves the group's others inspected and pruned (verifies spec: BKJ)
- [ ] A base backup taken by bestool carries the four replay-start tags, and shows as recoverable from its moment on the archive (verifies spec: BAK, BKJ)
- [ ] Against a real bucket: maintenance deletes what replay from the oldest retained base backup does not need, and leaves an archiving cluster's archive with no base backup yet (verifies spec: BKJ)

## Operator views

- [x] The fleet default switches on and back to unset, recording who set it (verifies spec: BKO)
- [x] The fleet archiving schedule shows weekly until set, saves an interval, and resets to weekly (verifies spec: BKO)
- [x] The group view sets the group's switch and each machine's, showing what each inherits (verifies spec: BKO)
- [x] Each archive shows its state, positions, gaps, what it can recover to, and size (verifies spec: BKO)
- [x] A machine with no cluster able to archive cannot be switched on, and says why (verifies spec: BKO)
- [x] The machine page shows the schedule is from the archiving chain, and overrides and resets the machine's archiving schedule (verifies spec: BKO)
