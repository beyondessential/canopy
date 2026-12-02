# Inventory and unify device authentication methods

Direction H (principals, credentials, global roles, grants) is being designed under `design/`; the brief is `design/direction-h-brief.md`. Notes here record the technical decisions taken along the way.

## Notes

### Grant storage

Tailnet grants and machine grants share one `grants` table with an `origin` column (`tailnet`, `machine`).

- Everything but the condition is common to both kinds: name, the roles given (one grant-roles join table), suspension (who, when, why), last used, and whether the grant is its origin's default case. Holdings "through grant X" reference one table, and Query permissions, the self-reduction confirmation and suspension read both kinds without a union.
- The condition is stored as one nullable column set per origin, in the shape `database::issues::Scope` uses: capability key, operator and value for a tailnet grant; field and a typed value for a machine grant, with `group_id` a real foreign key so a group condition follows the group's lifecycle. A `CHECK` holds each column set to its origin, and allows all of them null only on the default case. A partial unique index allows one default per origin.
- In Rust the condition is one `GrantCondition` enum mapped to and from the columns (`from_columns` / `to_columns`), never matched over the columns by hand.
- Separate tables would only pay off if the two kinds diverged, for example tailnet grants carrying policy-sync state machine grants never need. Revisit then.
