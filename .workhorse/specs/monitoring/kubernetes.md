---
id: K8S
---

# Kubernetes monitoring

These requirements apply to the monitoring of the applications that run on Kubernetes clusters, to the Kubernetes cluster relay in each Kubernetes cluster, and to the registry of Kubernetes clusters.

## Terminology

### Kubernetes cluster

A Kubernetes cluster whose applications Canopy monitors.

### Kubernetes cluster relay

The component Canopy runs inside a Kubernetes cluster to determine that Kubernetes cluster's checks and file them with Canopy.

### Substrate

The handling a Kubernetes cluster gives the workloads scheduled on it, at any grain other than one application.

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


## Kubernetes cluster relay connection

Canopy MUST read a Kubernetes cluster only through the Kubernetes cluster relay running inside it.
Canopy MUST NOT reach a Kubernetes cluster's API itself.
The Kubernetes cluster relay holds the permissions over its Kubernetes cluster's objects.
Canopy MUST NOT hold a credential to a Kubernetes cluster.
A Kubernetes cluster relay MUST open its connection to Canopy outward.
Canopy MUST NOT open a connection to a Kubernetes cluster.

A Kubernetes cluster relay's connection is continuous.
Canopy MUST observe the loss of a Kubernetes cluster relay from the connection itself, without waiting for a request to fail.

A Kubernetes cluster relay authenticates as a [device](../overview.md#device) holding Write on cluster relay connection (see [ACCROL](../private-server/access/roles.md#the-catalogue)), and that device belongs to no machine.
Canopy MUST create, authenticate, track and revoke that device as it does any other (see [DTR](../private-server/device-trust.md)).

### Connection content

A Kubernetes cluster relay MUST determine the checks of its Kubernetes cluster and of the applications on it, under both of its [check sources](#check-source-subjects), and file the results with Canopy.
A Kubernetes cluster relay MUST file a check when that check's result changes.
A Kubernetes cluster relay MUST refile every check it holds periodically.

A Kubernetes cluster relay MUST NOT send Canopy anything other than a filed check, an answer to one named question, or the outcome of an action Canopy asked for.
A Kubernetes cluster relay MUST NOT send Canopy an object of its Kubernetes cluster.

Canopy MUST NOT ask anything of a Kubernetes cluster relay other than whether it is connected and answering, for [registration](#registration).

> [!NOTE]
> Canopy's authority over a Kubernetes cluster is this set of requests, each scoped to the needs of a check or of an operator action, and no set of permissions over the Kubernetes cluster's objects.

## Kubernetes cluster registry

Canopy MUST register and manage Kubernetes clusters through the operator interface, on a settings page, and MUST NOT take a registration from its own startup configuration.
A registered Kubernetes cluster is a name and the device of its Kubernetes cluster relay.
Canopy MUST support several registered Kubernetes clusters at once.
Canopy MUST read the Kubernetes cluster it runs in through a Kubernetes cluster relay, as it reads any other.

### Registration

Canopy MUST offer an administrator the registration of a Kubernetes cluster by naming it.
Canopy MUST trim the name and MUST refuse a blank one.
On registration Canopy MUST mint the credential of its Kubernetes cluster relay and return its private key once, for the administrator to install into the Kubernetes cluster, as it does for any provisioned credential (see [DPK](../private-server/provisioned-credentials.md)).
Registration MUST create the device of the Kubernetes cluster relay, and Canopy MUST NOT require that device to be created apart from it.
Canopy MUST offer an administrator the re-issue of a Kubernetes cluster relay's credential, for a draft and for a registered Kubernetes cluster, and MUST return its private key once as it does on registration.
A re-issue MUST deactivate every key the Kubernetes cluster relay's device held before it.

Canopy MUST confirm that the Kubernetes cluster relay is connected and answering before it registers the Kubernetes cluster.
Registration MUST NOT depend on the Kubernetes cluster relay's access to its Kubernetes cluster being complete.
A Kubernetes cluster relay whose access is incomplete MUST report each thing it cannot do as a check (see [Checks determined about the substrate](#checks-determined-about-the-substrate)).

### Draft registrations

Canopy MUST keep an unconfirmed registration as a draft, holding the Kubernetes cluster's name and the device of its Kubernetes cluster relay.
A draft MUST become a registered Kubernetes cluster when that Kubernetes cluster relay connects and answers.
A draft MUST NOT host applications, be offered as an application's host, or carry checks.

Canopy MUST keep a draft until an administrator removes it.

## Kubernetes cluster page

The operator interface MUST give each registered Kubernetes cluster a page of its own, addressed as [FLT](../servers/overview.md#navigation) defines.
The page MUST present the Kubernetes cluster's health, its reachability, the checks filed against it with the controls each check carries (see [CHK](checks.md#operator-controls)), and the applications the Kubernetes cluster hosts.
The operator interface MUST NOT present a Kubernetes cluster's checks on an application (see [CHK](checks.md#filing-target)).

The page MUST present how long the Kubernetes cluster may go unheard before it is unreachable, and MUST offer an administrator to set it.
Canopy MUST refuse a threshold that is not positive.
A Kubernetes cluster's reachability is graded against that threshold as [CHK](checks.md#reachability) defines.

The registry SHOULD link each registered Kubernetes cluster to its page.
An application's page MUST name the Kubernetes cluster the application runs on.
The operator interface SHOULD offer the registration of a Kubernetes cluster and the re-issue of its credential on the registry, apart from the Kubernetes cluster's page.

## Check source subjects

A Kubernetes cluster relay files under two [check sources](checks.md#check-source), `alertd` and `kubernetes`.
A check MUST belong to one of them by its subject, whether or not it has a counterpart on other hosts.

The subject of the `alertd` check source is one application: its database, its version, its API, its sync state and the duties it is to run.
A condition about that subject MUST be the same check on a Kubernetes cluster as on a machine running the Tamanu services directly.
A check about one application that is expressible only in Kubernetes MUST be filed under `alertd`.

The subject of the `kubernetes` check source is the substrate.
A substrate condition is coarser than one application, such as a namespace or the Kubernetes cluster, or finer, such as a pod that cannot be scheduled or a volume that does not bind.
A condition of a whole Kubernetes cluster MUST be filed at that grain, and MUST NOT be filed against the applications running there.

## Checks determined about the substrate

Under the `kubernetes` check source, a Kubernetes cluster relay MUST determine checks about the substrate, and MUST file each at the grain its condition holds for.
Canopy MUST accept the `kubernetes` check source from a Kubernetes cluster relay only (see [CHK](checks.md#check-sources)).
A check of the `kubernetes` check source MUST register already reviewed, with the policy and documentation its condition warrants.
Each of its check names MUST be one catalogue entry across the fleet, whichever Kubernetes cluster or application it is filed against (see [CHK](checks.md#names)).

A Kubernetes cluster relay MUST determine these checks from the Kubernetes cluster's own objects, read through the Kubernetes cluster's API.
These checks MUST NOT depend on any other monitoring system in the Kubernetes cluster.

Where a Kubernetes cluster relay has not been granted a permission a check needs, it MUST file that check as broken, naming the permission refused.
A Kubernetes cluster relay MUST NOT leave absent a check it cannot read.

Per application, a Kubernetes cluster relay MUST determine that the application's workloads can be placed, no pod of it being unschedulable, and that its volumes are bound.
A check about a namespace MUST target the namespace's group.
A check about the Kubernetes cluster MUST target the Kubernetes cluster (see [CHK](checks.md#targets)).

### Checks about the whole Kubernetes cluster

Each core component of a running Kubernetes cluster, such as an ingress controller, a Kubernetes operator for databases or a node provisioner, MUST have a check of its own, with its own detail and documentation.
Where one condition holds several times over in a Kubernetes cluster, it MUST be one check with an instance for each (see [CHK](checks.md#checks-with-instances)).

Operators reach a Kubernetes cluster's API over the tailnet, through the API proxy of the Tailscale Kubernetes operator.
One check MUST report whether that proxy is healthy, apart from any check of the ingress that serves the applications.
The proxy is healthy while its workload is ready and the Tailscale Kubernetes operator reports it connected to the tailnet.
Where the proxy runs inside the Tailscale Kubernetes operator, which then reports nothing about its own tailnet connection, the check MUST read only that the Tailscale Kubernetes operator is ready, and its detail MUST say that the tailnet connection was not read.
A Kubernetes cluster relay MUST NOT file this check for a Kubernetes cluster that runs no API proxy in either form.

Each node pool of a Kubernetes cluster MUST be an instance of one node pool check.
A node pool MUST fail when it is not ready, or when the nodes it launches do not register with the Kubernetes cluster.
Whether a node pool's node class can launch nodes is the node class's condition, and a node pool MUST NOT fail on account of it.

### Workloads broadly not running

One check MUST report the share of a Kubernetes cluster's workload that is running: the desired replicas that are ready, summed across the Kubernetes cluster's Deployments, StatefulSets and DaemonSets and its database clusters.
This check is the Kubernetes cluster's own condition, and MUST NOT be derived from the checks of its applications.

The share MUST be counted against the replicas each workload asks for, so a workload whose pods cannot be created counts as not running.
The share MUST leave out of both sides:

- a workload scaled to zero;
- a hibernated database cluster, which still names its instances while none is running;
- Jobs, which run to completion.

The check MUST grade the share in three bands: passed at 90% or above, warning from 80% up to 90%, and failed below 80%.
Crossing back over an edge MUST take 5 points more than falling across it: a warning passes again only above 95%, and a failure lifts to a warning only above 85%.
A share sitting on an edge MUST hold the result it last had.

The check MUST fail at once below 50%.
The check MUST fail after 2 minutes below 70%, and after 5 minutes below 80%.
The check MUST warn after 5 minutes below 90%.
Each period MUST be measured from when the share went under that line and stayed under it, and the most urgent result that holds is the check's result.
Recovery MUST take effect as soon as the share crosses back over its edge.

> [!NOTE]
> A shallow dip is the shape of a rolling deploy and passes on its own; a deep one is not something a deploy does.

The check's detail MUST carry the share as a number, for a policy rule to regrade the check by (see [CHK](checks.md#policy)).

A Kubernetes cluster relay that has just started holds none of the history a band or a period depends on.
Until it holds that history, it MUST file this check only where the result does not depend on history, which is above 95% and below 50%, and MUST NOT file it otherwise.
Canopy MUST keep the state last filed for this check while the Kubernetes cluster relay files nothing for it.
A filing of this check stands on its own, and Canopy MUST NOT read it as part of a complete report.

## Reachability

A Kubernetes cluster is reachable while its Kubernetes cluster relay is reporting on it, and an application on it is reachable while the Kubernetes cluster relay is reporting on that application, as [CHK](checks.md#reachability) defines for every target.
Reachability MUST NOT stand for whether an application is serving, which its checks carry.
