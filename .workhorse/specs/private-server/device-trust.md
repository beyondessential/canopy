---
id: DTR
---

# Device trust model

These requirements apply to the devices Canopy records: the role each holds, how a device comes to exist, how it authenticates, and how its access is revoked.

## Terminology

### Device

A record that authenticates to Canopy, holding a role.

### Identity

The active keys and tailnet identity a device authenticates by.

## Roles

Every device MUST hold exactly one role, which is one of `admin`, `machine`, `releaser`, `backup-restore` and `relay`.
Canopy MUST record a device at its role from the moment it creates the device.
Canopy MUST read `server`, given to it as a role, as the `machine` role, and MUST store and present that role as `machine`.
Wherever Canopy admits a device by its role, it MUST also admit a device of the `admin` role, except on the [Kubernetes cluster relay connection](../monitoring/kubernetes.md#kubernetes-cluster-relay-connection), which MUST admit the `relay` role alone.

The machine a device belongs to is governed by [FLT](../servers/overview.md#cardinality), and the resolution of that machine for a request by [FLT](../servers/overview.md#machine-resolution).

> [!NOTE]
> The `admin` role is a device's role and confers no access level on an operator (see [ADM](access-levels.md#the-levels)).

## Device creation

Canopy MUST NOT create a device other than by [enrolment](#enrolment), by [tailnet attachment](#tailnet-attachment), or by provisioning a credential (see [DPK](provisioned-credentials.md)).
Canopy MUST NOT create a device in authenticating a request.

## Enrolment

Enrolment binds a device to a machine at the request of the [machine agent](../overview.md#machine-agent) on that machine.

Canopy MUST NOT enrol a machine unless the machine agent presents the machine's current enrolment ticket (see [FLT](../servers/overview.md#machine-creation)) and proves possession of the private key whose public key it enrols.
Canopy MUST NOT accept an enrolment ticket for more than one enrolment.
Canopy MUST refuse to enrol an archived machine.
Canopy MUST refuse to enrol a key that is an active key of a device belonging to another live machine.

An enrolment MUST leave the machine with a device at the `machine` role that holds the enrolled key as an active key.
Where the machine's device holds no active key, the enrolment MUST add the enrolled key to that device.
Where the machine's device holds a different active key, the enrolment MUST revoke that device and MUST bind another device to the machine in its place.

Canopy MUST audit each enrolment (see [AUD](../platform/audit-log.md#actors)).

## Tailnet attachment

Tailnet attachment gives a device the tailnet identity of a tailnet node an administrator names.
A device holds at most one tailnet identity, which names one tailnet node.
A tailnet identity MUST be held by at most one device.

Canopy MUST NOT attach a tailnet identity other than at an administrator's request.
Canopy MUST refuse an attachment that names no node on the tailnet.
Canopy MUST refuse to attach to a device a tailnet identity that another device holds.

Attaching a tailnet node to a machine MUST bind to the machine the device that holds the node's tailnet identity.
Where no device holds it, Canopy MUST create a device at the `machine` role that holds it, and MUST bind that device to the machine.
Canopy MUST refuse to attach a tailnet node to a machine where the device holding the node's tailnet identity belongs to another live machine.

## Authentication

Canopy MUST authenticate a request as a device by the device's [identity](#identity), by exactly one means, fixed by the path the request arrives on.
On the internet-facing path, Canopy MUST authenticate a request as the device that holds, as an active key, the public key of the certificate the client presents over mutual TLS.
On the tailnet path, Canopy MUST authenticate a request as the device whose tailnet identity names the calling tailnet node.

Canopy MUST refuse a request that authenticates as no device.
Canopy MUST refuse a request whose device holds a role the endpoint does not admit.

## Revocation

A device is revoked once none of its keys is active and it holds no tailnet identity.
Canopy MUST offer an administrator the deactivation of a device's keys and the detachment of its tailnet identity.
Canopy MUST keep a revoked device and its role.

Archiving a machine MUST revoke its device and MUST unbind that device from the machine.
Archiving an application MUST NOT revoke a device.
