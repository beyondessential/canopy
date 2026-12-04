---
id: K8S
---

# Kubernetes monitoring

These requirements apply to Kubernetes clusters as hosts of applications and as targets of checks.

## Terminology

### Kubernetes cluster

A Kubernetes cluster whose applications Canopy monitors.

## The shape Canopy relies on

A namespace holds one environment: one group's applications at one rank.
Separate ranks of one group are separate namespaces.
An application on a Kubernetes cluster is ranked on its own, and arrives pending (see [GRP](../servers/groups.md#environments)).

Within a namespace, each central and each facility has its own Postgres instance and its own workloads per duty.
No database and no workload is shared between duties or between applications.
A namespace's contents map onto applications one for one, each with its own set of workloads and its own database.

## Kubernetes cluster as host

A Kubernetes cluster is a [host](../servers/overview.md#host).
Canopy MUST hold an application on a Kubernetes cluster as it holds any application, with the same check state, health, incidents and operator controls (see [CHK](checks.md)).
The machine facts of an application on a Kubernetes cluster are defined by [FLT](../servers/overview.md#cardinality), and the target of a check about its host by [CHK](checks.md#targets).

An application on a Kubernetes cluster MUST take its group from the namespace it is deployed in.

A condition of a whole Kubernetes cluster MUST be held against the Kubernetes cluster, and MUST NOT be held against the applications running there.
The operator interface MUST NOT present a Kubernetes cluster's checks on an application (see [CHK](checks.md#filing-target)).

## Reachability

A Kubernetes cluster, and each application on it, is reachable while something is reporting on it, as [CHK](checks.md#reachability) defines for every target.
Reachability MUST NOT stand for whether an application is serving, which its checks carry.

Each Kubernetes cluster MUST carry how long it may go unheard before it is unreachable, and Canopy MUST refuse a threshold that is not positive.
