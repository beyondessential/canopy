# Canopy keys for encrypted WAL archives: test cases

Scenarios for base keys on the device API, retention, escrow and decommission. Each is covered by an automated test unless unticked.

## Minting (verifies spec: BAK#base-keys)

- [x] A backup request naming a run and a system identifier returns a recipient, and the same recipient on every repeat for that run
- [x] A second run gets a different recipient
- [x] The identity held in the secret store answers to the returned recipient
- [x] No identity is ever returned to a backup request
- [x] Two requests for one run at once agree on one key, and the held identity is the one that recipient answers to
- [x] A system identifier without a run id, or on a restore, is a 400
- [x] A system identifier with no archive on record for the machine and type gets credentials and no recipient, and nothing is minted; the run is keyed once the archive is on record
- [x] A system identifier naming another cluster for a run that already has a key is a 409
- [x] With no secret store, the request is a 502, nothing is minted and no credentials are issued
- [x] Minting is recorded against the run with no key material in the entry

## Restore identity (verifies spec: BAK#archive-reads)

- [x] A restore naming a snapshot gets the identity of that base backup's key, and not another run's
- [x] A restore naming no snapshot gets no identity
- [x] An unknown snapshot, a snapshot that is not a base backup of the archive, and another machine's base backup are each a 409
- [x] Issuing an identity is recorded against the snapshot with no key material

## Retention (verifies spec: BKJ#wal-archive-maintenance)

- [x] A key goes once the oldest retained base backup's key was minted after it, and the oldest base backup's own key stays
- [x] Keys of runs that produced no base backup go on the same condition
- [x] Nothing goes with no retained base backup, or where the oldest has no key
- [x] A deleted key is gone from the secret store and the database, and a repeat pass leaves the rest
- [ ] Whole-archive deletion removes objects, then keys, then the record (needs an object store; covered by the order in code)

## Detection (verifies spec: BKJ#wal-archive-signals)

- [x] wal-reconcile is not raised for a segment before the oldest retained base backup's replay start
- [x] wal-reconcile is not raised for an archive with no retained base backup

## Escrow and decommission

- [x] The recovery escrow carries each base key with its archive and run, and names an identity the store cannot give up (verifies spec: BKJ#recovery-escrow)
- [x] Decommission deletes every base key of the group's archives with the passphrase, and a repeat does the same (verifies spec: BKO#per-group-configuration)

## Canopy's reading (verifies spec: BKJ#inspection)

- [x] Canopy reads a history file encrypted to a minted recipient with the held identity, and verifies the keyed checksum, whichever of two recipients it was written to
- [x] A history file no held identity opens, or whose checksum is missing, differs, or sits under another recipient's key id, or that is not an age file, is unreadable; so is one read with no identity held
- [x] A base key whose identity the store cannot give up is left out and the archive's others are used
