---
id: USER
---

# Replica database users

These requirements apply to the login roles [PGRO](overview.md) provisions in each restored database, and to how their credentials are exposed for connection.

## Provisioning

PGRO MUST provision a replica's roles once for each [restore](overview.md#restore), as part of the restore's initialisation.
A change to a replica's users MUST take effect on the next restore.
PGRO MUST NOT alter roles in a restore that is already running, other than as [Analytics user](#analytics-user) specifies for redaction.
PGRO MUST NOT drop a role it created.

> [!NOTE]
> A process that uses the database can then make its own changes to the roles without PGRO undoing them.

## Analytics user

PGRO MUST provision a primary login role, the analytics user, named `analytics`.
PGRO MUST generate the analytics user's password and store it with the username in the Secret `<replica>-creds`, under the keys `username` and `password`.
PGRO MUST present the replica's connection details in the replica's status (see [PGRO](overview.md#postgresphysicalreplica)).

On every restore, PGRO MUST create the role if it does not exist and MUST reset it to this state:

- its attributes are `LOGIN` and none of `SUPERUSER`, `CREATEDB`, `CREATEROLE`, `REPLICATION` and `BYPASSRLS`;
- every role membership it held is revoked;
- its password is the generated one.

PGRO MUST reset a role of that name restored from the source PostgreSQL cluster the same way.

PGRO MUST then grant the role its permissions:

- on PostgreSQL 14 or later, for a replica with no persistent schemas, no redaction and no migration target, `pg_read_all_data` and `EXECUTE` on every function;
- for every other replica, including any replica on a PostgreSQL version below 14, `SUPERUSER`, for at least the restore's initial provisioning.

> [!NOTE]
> `pg_read_all_data` covers `SELECT` on every table, view and sequence and `USAGE` on every schema, and does not cover the execution of functions.
> Function execution otherwise reaches the analytics user only through `PUBLIC`, which the [database-wide lockdown](#database-wide-lockdown) closes.

On a replica with redaction and no persistent schemas, PGRO MUST demote the role to the `pg_read_all_data` grant once redaction completes, whether or not the replica has a migration target.
PGRO MUST NOT demote the role on any other account.
On a replica with persistent schemas, or with a migration target and no redaction, PGRO MAY keep the role at `SUPERUSER` for as long as the restore runs.

## Extra users

A replica MAY carry further login roles, declared through the `extra_users` parameter of the `analytics` intent (see [INT](intents.md#parameters)).
The parameter is a comma-separated list, each entry one of:

| entry | meaning |
| --- | --- |
| `name` | a role with access to no schema |
| `name:schema1+schema2` | a role with access to the schemas named after the colon, joined by `+` |

For example, `reporting,dbt_reader:dbt+staging` declares two roles.
PGRO MUST ignore an entry whose name is the analytics user's.

On every restore, PGRO MUST create each extra user if it does not exist and MUST reset it as it resets the analytics user: `LOGIN`, none of `SUPERUSER`, `CREATEDB`, `CREATEROLE`, `REPLICATION` and `BYPASSRLS`, and every role membership revoked.
PGRO MUST reset a role of that name restored from the source PostgreSQL cluster the same way.
PGRO MUST make every session of an extra user read-only, whatever the replica's own mode.
PGRO MUST NOT make any other role's sessions read-only on account of an extra user.

For each schema in an extra user's list, in each database where the schema exists, PGRO MUST grant the role:

- `USAGE` on the schema;
- `SELECT` on every table and sequence the schema holds at the time;
- by default privileges, `SELECT` on every table the analytics user creates in the schema afterwards.

PGRO MUST skip, without error, a schema in a database where it does not exist.
PGRO MUST apply these grants after the database-wide lockdown.
PGRO MUST NOT grant an extra user anything else.

> [!NOTE]
> The persistent-schemas migration runs as the analytics user, so the default privileges cover the tables it creates.
> A table another role creates in the schema is not covered.
> Every restore is a fresh database, so a grant made to an extra user by any other means does not carry into the next restore.

PGRO MUST generate a password for each extra user and store it in a Secret of its own, named `<replica>-user-<name>-creds`, where `<name>` is the role's name reduced to the characters a Kubernetes object name allows.
The Secret's `username` key MUST carry the role's name unaltered.
The Secret MUST be owned by the replica, so that deleting the replica deletes it.
PGRO MUST create the Secret before the restore's initialisation runs.
A replica's status carries no extra user: each extra user's Secret is found by its name.

## Database-wide lockdown

PGRO MUST run the lockdown in every connectable database of every restore, `template1` included.
PGRO MUST run it whether or not the replica has extra users, persistent schemas, redaction or a migration target.

> [!NOTE]
> A restore is physical, so it carries the catalogue rows of the source PostgreSQL cluster: ownership, direct grants and grants to `PUBLIC` survive the reset of a role's attributes.
> A lockdown run only for replicas with extra users would leave a replica whose last extra user was removed with `PUBLIC`'s grants revoked and no record that they had been.
> A database created without a named template is copied from `template1`.

The lockdown MUST, for the analytics user and for each extra user:

1. reassign every object the role owns to the `postgres` superuser, keeping the objects;
2. revoke every direct grant the role still holds.

The lockdown MUST revoke `PUBLIC`'s privileges on every schema, table, view, sequence, materialised view, foreign table and function, in every schema and not in `public` alone.
The lockdown MUST revoke `PUBLIC`'s default privileges for objects not yet created.
The lockdown MUST NOT touch the system catalogues, the information schema, or the temporary and toast schemas.

> [!NOTE]
> PostgreSQL privileges are additive and no role can be denied a privilege `PUBLIC` holds, so the privilege comes off `PUBLIC` itself.
> Access to the system catalogues through `PUBLIC` is the access a role with no grants keeps.

PGRO MUST clear the password of every role restored from the source PostgreSQL cluster before the lockdown.

After the lockdown, PGRO MUST grant each extra user its schemas as [Extra users](#extra-users) specifies.
