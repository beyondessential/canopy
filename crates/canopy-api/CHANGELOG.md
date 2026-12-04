# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [3.1.3](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v3.1.2...bes-canopy-api-v3.1.3) - 2026-12-04

### Other

- update generated.rs, openapi.json, api-types.ts

## [3.1.2](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v3.1.1...bes-canopy-api-v3.1.2) - 2026-12-04

### Other

- Merge origin/main into claude/affectionate-ritchie-57qt4e
- utoipa 6, utoipa-swagger-ui 10, jsdom 31 and regenerated API documents
- *(generated)* regenerate the OpenAPI documents and clients after the update from main (A8)

## [3.1.1](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v3.1.0...bes-canopy-api-v3.1.1) - 2026-12-04

### Fixed

- *(public-server)* serve the machine's tags to a box with several applications (B8)

### Other

- Merge pull request #791 from beyondessential/claude/affectionate-ritchie-57qt4e
- Merge main into dependabot roll-up
- roll up open dependabot bumps
- *(generated)* regenerate the public OpenAPI and client for application_key (X7)

## [3.1.0](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v3.0.1...bes-canopy-api-v3.1.0) - 2026-12-02

### Added

- *(backup)* archive credentials on their own endpoint, and the operator's WAL archiving views (M7)
- *(public-server)* capabilities in status pushes, and the issuer for a box's agent (C7)

### Fixed

- *(public-server)* accept a cluster report carrying a field Canopy does not know (M7)

### Other

- *(backup)* read WAL archives with bestool's barman library, by replay position (M7)
- *(public-server)* WAL archive reports, naming, target and credentials (M7)
- point code citations at the renamed spec headings (Q7)

## [3.0.1](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v3.0.0...bes-canopy-api-v3.0.1) - 2026-11-26

### Other

- build publishes reports

## [3.0.0](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v2.0.1...bes-canopy-api-v3.0.0) - 2026-11-10

### Added

- *(public-server)* remove the public GET /applications listing (H6)

## [2.0.1](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v2.0.0...bes-canopy-api-v2.0.1) - 2026-11-10

### Fixed

- *(packages)* refuse a malformed or implausible package report (R5)

### Other

- generic post-migration steps
- pair rebuild steps with total
- keep rebuild steps with their total
- lookup rebuild timings
- update 36 files

## [2.0.0](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.1.2...bes-canopy-api-v2.0.0) - 2026-11-04

### Other

- raise the api major
- build schemas per environment

## [1.1.2](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.1.1...bes-canopy-api-v1.1.2) - 2026-10-21

### Other

- address review round 5: refuse label-spelled application types, log why nothing signs, bound discovery startup, revoke from what removal deletes
- POST /identity-tokens: refusals in order, claims and subject, issuance and not-granted audit entries; regenerated documents and client
- update 5 files
- audit the in-scope handlers and device API, the log page and its endpoints, fleet query tool

## [1.1.1](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.1.0...bes-canopy-api-v1.1.1) - 2026-10-12

### Other

- update 15 files

## [1.1.0](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.0.3...bes-canopy-api-v1.1.0) - 2026-10-05

### Added

- *(statuses)* accept instanced checks and per-check detail (B4)

### Fixed

- *(canopy-api)* report a reason for refusals only, falling back to the detail past a blank title (F4)
- *(certificates)* close the declared-elsewhere probe, refuse contradicting types distinctly, keep denial notes operator-side (F4)
- *(statuses)* read a non-object instances or detail as a flat field

### Other

- update 2 specs, update 30 files

## [1.0.3](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.0.2...bes-canopy-api-v1.0.3) - 2026-09-28

### Other

- parse and format what the generator emits
- keep the payload plumbing in the crate
- refuse a path value that resolves a segment away
- refuse a path value that would change which request is made
- carry binary and text bodies in the generated client

## [1.0.2](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.0.1...bes-canopy-api-v1.0.2) - 2026-09-20

### Other

- Merge branch 'feat/group-scoped-artifacts' into feat/reporting-schemas
- Merge branch 'epic/deployment-artefacts' into feat/group-scoped-artifacts

## [1.0.1](https://github.com/beyondessential/canopy/compare/bes-canopy-api-v1.0.0...bes-canopy-api-v1.0.1) - 2026-09-14

### Fixed

- *(ci)* release-plz manages only the API client; deploy every push again

### Other

- correct the error field contract
- store migration error

## [1.0.0](https://github.com/beyondessential/canopy/releases/tag/bes-canopy-api-v1.0.0) - 2026-09-04

Initial release.
