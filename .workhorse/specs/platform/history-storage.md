---
id: HST
---

# History storage

These requirements apply to the storage of Canopy's high-volume histories.

## Terminology

### History

One of the three high-volume records Canopy keeps over time: every ingested status push (see [STA](../public-server/statuses.md)), every authenticated device connection, and the audit log (see [AUD](audit-log.md)).

### Weekly range

The span of storage that holds one week of one history.

## Weekly ranges

Canopy MUST store each history in weekly ranges.
A read of a history bounded to a window of time MUST touch only the weekly ranges that window covers.

## Provisioning ahead

A write to a history succeeds only while a weekly range covering its timestamp exists.

Canopy MUST keep at least four weeks of future weekly ranges provisioned for each history.
Canopy MUST maintain those weekly ranges for as long as it is running, and MUST NOT depend on an external schedule to do so.

Provisioning MUST be idempotent, changing nothing where the weekly ranges it would create already exist.
Canopy MUST allow provisioning to run at any time, and by more than one component at once.
Provisioning a weekly range MUST NOT block or delay a read or a write of the history it extends.
A long-running read of a history MUST NOT delay provisioning.

## Running short

Canopy MUST report how much future range each history has left.
Canopy MUST raise a self-alert (see [SELF](../private-server/self-alerts.md)) as a warning when a history has less than two weeks of future range left.
Canopy MUST raise that self-alert as a failure when a history has less than one week of future range left.
The self-alert MUST name each history that is short and the date its weekly ranges run out.
Canopy MUST clear the self-alert once every history is provisioned ahead again.

## Recording a connection

Canopy MUST record an authenticated device connection as part of accepting the request.
When the record cannot be written, Canopy MUST let the request proceed.
Canopy MUST NOT fail a device's authentication because the connection history cannot be written.
