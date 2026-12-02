---
id: DBR
---

# Database connection resilience

These requirements apply to how Canopy's private and public servers obtain a connection to Canopy's own database from a pool of connections to the database's current primary.

## Retry

Canopy MUST retry a connection attempt that fails because the primary is unreachable, until a connection succeeds or the retry window has passed.
The wait between attempts MUST grow with each attempt, up to a ceiling.
The retry window MUST cover a failover of the primary.
The retry window MUST be short enough that an operator can tell a passing failover from a database that is down.

Each attempt to reach the database server MUST be limited in time, so that a server that has stopped answering counts as a failed attempt.
The whole of a request's wait for a connection, retries included, MUST have a fixed upper limit.

A request that obtains a connection within the retry window MUST proceed and return as a request that obtained one on its first attempt does.
The response to such a request MUST NOT indicate that a retry happened.

## Waiting for a busy pool

A request that finds every connection in use MUST wait for a connection to be returned, up to the same upper limit.
Canopy MUST report a wait that reaches that limit at once, and MUST NOT retry it.

## Persistent failure

Canopy MUST report a failure that persists past the retry window exactly as it reports a connection failure that was not retried, with the same error and the same status.
The report MUST NOT mark the failure as having been retried.

## Connection reuse

Canopy MUST return to the pool a connection that a request hands back in good order.
Canopy MUST close a connection that a request hands back broken, or still inside a transaction because the request ended part-way through.
Canopy MUST NOT hand such a connection to another request.
Canopy MUST check a pooled connection against the database server before handing it out, and MUST replace a connection that fails the check with a fresh connection.
