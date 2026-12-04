---
id: ACC
---

# Access

These requirements apply to who may call Canopy: the principals it knows, the credentials a request is matched to a principal by, how a request is decided, and the suspensions and guards over all of it.

## Terminology

### Principal

One identity known to Canopy, which holds credentials and roles and is the actor the audit log names.

### Credential

One way of authenticating, held by one principal.

### Live principal

A principal that is not suspended.

### Bound principal

A principal bound to one machine, which acts for that machine alone (see [DTR](../device-trust.md#enrolment)).

### Effective permissions

The union of the permissions of every live role a principal holds through a live holding (see [ACCROL](roles.md#holdings)).

## Principals

A principal is one of these kinds:

| kind | made |
| --- | --- |
| person | by Canopy, from a tailnet login, just in time |
| machine | by enrolment or tailnet attachment (see [DTR](../device-trust.md)) |
| service | by an administrator |
| CI workflow | by an administrator |
| fleet query agent | by an administrator |

Canopy MUST give each principal a name unique among principals.
Canopy MUST name a person principal by its tailnet login, and a machine principal by its machine's name.
Canopy MUST refuse a blank name, and a name another principal holds, compared ignoring case.

Canopy MUST make a person principal, holding the tailnet login credential for its login, on the first request bearing that login, and when the tailnet policy first names that login as a source of a tailnet grant (see [ACCGRT](grants.md#tailnet-grants)).
Canopy MUST NOT make a person principal in any other way.
Canopy MUST NOT delete a person principal.

> [!NOTE]
> Tailscale owns a person's identity, so suspension, not deletion, is how Canopy stops one.

Canopy MUST offer an administrator to create a principal of the service, CI workflow and fleet query agent kinds, and to delete one.
Deleting a principal MUST revoke every credential it holds and end every holding it has.
Canopy MUST keep a deleted principal's name in the audit entries naming it.

## Credentials

A credential is one of these kinds:

| kind | identifies | presented on |
| --- | --- | --- |
| enrolled key | one public key | the internet-facing device API, by mutual TLS, and the [Kubernetes cluster relay connection](../../monitoring/kubernetes.md#kubernetes-cluster-relay-connection) |
| tailnet node | one tailnet node | the tailnet device API, by the calling node |
| tailnet tag | every tailnet node carrying one tag | the tailnet device API, by the calling node's tags |
| tailnet login | one person's tailnet login | the operator interface and the operator path of the [fleet query interface](../mcp.md#access), by tailnet user identity |
| GitHub Actions claim | runs of one workflow file of one repository, in one deployment environment where it names one | the internet-facing device API, as a bearer token |
| bearer token | a secret Canopy minted | the internet-facing path of the fleet query interface, as a bearer token |

A credential MUST belong to exactly one principal.
Canopy MUST offer an administrator to add a credential to a principal, to edit one, and to revoke one.
Canopy MUST refuse to give a person principal any credential other than its tailnet login.
Canopy MUST refuse to give a tailnet login credential to any principal other than a person principal.
Canopy MUST refuse a credential identical to a live credential another principal holds.
Revoking a credential MUST refuse the next request presented with it.
Canopy MUST keep a revoked credential on its principal, marked revoked, with who revoked it and when.

How the enrolled key and tailnet node credentials are added, and what binds them to a machine, is defined in [DTR](../device-trust.md).

### Tailnet tag

A tailnet tag credential MUST match a request from every tailnet node carrying the tag, as the tailnet reports the node's tags.
Canopy MUST NOT make a principal for each node a tailnet tag credential matches.
Canopy MUST refuse to give a tailnet tag credential to a bound principal.

> [!NOTE]
> A node doing two jobs carries one tag, whose principal holds both jobs' roles, so that the node never matches two principals.

### GitHub Actions claim

A GitHub Actions claim credential names a repository, a workflow file in it, and optionally a deployment environment.
Canopy MUST match a request to a GitHub Actions claim credential only where the bearer token it presents is an identity token GitHub Actions issued that:

- is signed by a key GitHub Actions publishes for its issuer;
- names `https://token.actions.githubusercontent.com` as its issuer and the Canopy instance's configured audience as its audience;
- has not expired;
- carries the credential's repository as its `repository` claim, and the credential's workflow file as the path of its `workflow_ref` claim;
- carries the credential's deployment environment as its `environment` claim, where the credential names one.

Canopy MUST compare the repository and the workflow file exactly.
Canopy MUST refuse to give a GitHub Actions claim credential to a bound principal.

### Bearer token

Canopy MUST mint a bearer token's secret itself, and MUST present it once, in the response that mints it, and MUST NOT present or log it again.
Canopy MUST store a digest of the secret, and MUST NOT store the secret.
A bearer token MUST expire one year after it is minted, and Canopy MUST NOT offer a means of choosing or extending its lifetime.
Canopy MUST refuse to give a bearer token credential to any principal other than a fleet query agent.

## Requests

Canopy MUST match every request it authenticates to one principal, by the credential the request presents, by the one means the path it arrives on fixes.
Canopy MUST refuse a request whose credential matches no principal, or matches only a revoked credential.
Canopy MUST refuse a request whose credentials match more than one principal, and the refusal MUST name each principal matched.
Canopy MUST refuse every request a suspended principal makes.
Canopy MUST decide each request by the matched principal's effective permissions as they stand when the request arrives (see [ACCROL](roles.md#permissions)).
Canopy MUST refuse a request that needs a permission the principal's effective permissions do not hold.

Canopy MUST record, for each principal and for each credential, when it last matched a request.
Canopy MUST record, for a request matched by a tailnet tag credential, the tailnet node that made it.

Every audit entry for an action a principal took MUST name the principal as its actor (see [AUD](../../platform/audit-log.md#actors)).

## Suspension

Canopy MUST offer an administrator to suspend a principal, recording a reason, and to resume it.
A suspension MUST record who suspended the principal, when, and the reason.
Suspending a principal MUST refuse every request it makes from the next, including requests it would make through roles a tailnet grant gives it.
Suspending a principal MUST NOT revoke its credentials or end its holdings, and resuming it MUST restore both as they stood.

Canopy MUST hold no permission that denies.
A principal's access MUST narrow only by revoking one of its credentials, ending one of its holdings, suspending it, or suspending or editing a role or grant it holds through (see [ACCROL](roles.md#roles) and [ACCGRT](grants.md)).

## Guards

### Lockout

Canopy MUST refuse a change that would leave no live principal whose effective permissions hold Write on principals and Write on roles.
The refusal MUST say that the change would leave nobody able to edit principals and roles.

### Self-reduction

Before it applies a change that would take a permission from the effective permissions of the principal making it, Canopy MUST ask that principal to confirm the change.
Canopy MUST decide this by comparing the principal's effective permissions before the change with those after it, whatever the change is.
The confirmation MUST list each permission the principal would lose, grouped by the catalogue's sections (see [ACCROL](roles.md#the-catalogue)).
Where the change acts on a role or a grant, the confirmation MUST also name the other principals that would lose a permission by it.
Canopy MUST NOT apply the change until the principal confirms it.

> [!NOTE]
> The check is one comparison over every kind of change, so removing one's own role, revoking one's own credential, editing or suspending a role or grant one holds through, and suspending oneself all ask alike.

## Reporting permissions to a caller

Canopy MUST answer a caller that asks for its own principal and effective permissions, whatever permissions it holds.
Canopy MUST report a failure that is not an authorisation outcome, such as a tailnet policy that cannot be read, as an error, and MUST NOT report it as narrower permissions.

The operator interface MUST decide the controls of a whole session from one answer to the caller's effective permissions.
Until an answer arrives, the operator interface MUST withhold every control beyond reading.
The operator interface MUST keep the answer for the session and MUST refresh it periodically.
Where a refresh fails, the operator interface MUST keep the answer it holds.
While no answer has arrived and the request for one is failing, the operator interface MUST retry, and MUST tell the operator that their permissions are undetermined.
The operator interface MUST leave out a control that the operator's effective permissions do not reach.
A control the operator could use in a higher safety mode is presented as [SAFE](../safety-modes.md#presenting-graded-controls) defines.

## Presentation

The operator interface MUST present principals, roles, tailnet grants, machine grants and Query permissions under the access section of Canopy's settings.

### Principals list

The principals list MUST present each principal's name and kind, the kinds of credential it authenticates by, the roles it holds with how it holds each, when it last matched, and its status.
The principals list SHOULD list first the principals needing attention: suspended, holding a revoked credential, or holding a role whose direct holding ends within seven days.
The principals list SHOULD hold back machine principals, and person principals whose only role is held through the default tailnet grant, each as one row giving their number and offering to show them.

The page of a principal MUST present its credentials, live and revoked, the roles it holds with how it holds each, and its effective permissions, each with the role it comes through.
A principal's page MUST offer an administrator to add a credential of any kind the principal's kind may hold, and to add a role.

### Query permissions

The operator interface MUST offer, under the title Query permissions, the question "Who can [verb] [noun]?", with the verb and the noun each chosen in the sentence.
The answer MUST list every principal whose effective permissions hold the permission asked about, each with the role it comes through, how that role is held, and when the principal last matched.
The answer MUST also list each suspended principal that would otherwise hold it, marked suspended, with the reason.
The answer SHOULD give the machine principals holding it as one count.
