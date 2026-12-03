# Name an application by key when requesting an identity token

`POST /identity-tokens` names an application by `application_key` and `application_type` together, matched only against a key Canopy already holds, as [Identity tokens](../../specs/public-server/identity-tokens.md#requesting) (IDT) now describes.
A type alone is refused, and the type-only `application_of` lookup goes.

## Notes

- The pairing check runs in the handler, after the rate limit, not in serde: a serde rejection would come ahead of the rate limit and answer with the JSON extractor's error, not `bad-request`.
- The lookup is read-only and exact. `Application::from_report_key` with `create: false` is not it, because it still answers an unkeyed application of the type for a key Canopy doesn't hold.
- The generated client's `IdentityTokenArgs` is `#[non_exhaustive]` with a builder, so the new optional field is additive under `cargo-semver-checks`.

## Database

- [ ] `crates/database/src/applications.rs`: add `Application::by_reported_key(conn, machine_id, key)`, the live application on the machine holding exactly that key, or `None`. Tag it `// spec: IDT#requesting`.
- [ ] Database test in `crates/database/tests/it/application_reported_key.rs`: exact match only (case and surrounding whitespace differ → `None`), an archived application holding the key → `None`, and the same key on another machine → `None`.

## Handler (`crates/public-server/src/identity.rs`)

- [ ] `IdentityTokenArgs`: add `application_key: Option<String>` (`#[serde(default)]`), with a doc comment saying what it is and that it comes with `application_type`; reword the `application_type` doc to match.
- [ ] After the rate limit, refuse a request carrying one of the pair without the other with `AppError::BadRequest`, naming the missing member.
- [ ] Replace `application_of` with a lookup through `by_reported_key`, refusing with `IdentitySubjectNotFound` when no live application holds the key or the one holding it is of another type (two messages, neither disclosing Canopy's application id).
- [ ] Renumber the step comments to the spec's new refusal order (bad request is 2; everything after moves down one).
- [ ] `#[utoipa::path]`: add the 400 response, and reword the 404 to the key-and-type match.

## Errors and generated files

- [ ] `ERRORS.md` "Identity subject not found": describe a key and type naming no live application Canopy holds under that key, including the case of an application not yet reported under its key.
- [ ] `just gen-openapi && just gen-api`, in the foreground; commit `crates/public-server/openapi.json`, `crates/canopy-api/` and any private document changes it writes.

## Tests (`crates/public-server/tests/it/identity.rs`)

- [ ] Give the `placed` fixture's application a `reported_key`, and send `application_key` in every existing application-token request.
- [ ] A machine with two applications of one type under different keys: each key gets a token naming its own application.
- [ ] `application_type` without `application_key`, and `application_key` without `application_type`: 400 `bad-request`, nothing in the audit log.
- [ ] A key Canopy doesn't hold, with an unkeyed application of that type on the machine: subject not found, and the application is still without a key afterwards.
- [ ] A key held by an application of another type: subject not found.
- [ ] Rate limit still comes first: a device over the limit sending one member of the pair gets `rate-limited`.

## Finish

- [ ] `cargo fmt`, `just check`, `just test -p public-server identity`, `just test -p database application_reported_key`.
- [ ] Set the PR title to the repo's convention, e.g. `feat(public-server): name an application by key when requesting an identity token (X7)`.
