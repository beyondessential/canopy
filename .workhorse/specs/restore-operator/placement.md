---
id: PLACE
---

# Pod placement defaults

These requirements apply to the scheduling defaults [PGRO](overview.md) gives every pod it creates in its Kubernetes cluster.

## Configuration

PGRO MUST read the placement defaults from its ConfigMap, `postgres-restore-operator-config`.
Each of these keys is optional and holds a comma-separated list:

| key | entry | meaning |
| --- | --- | --- |
| `nodeSelector` | `key=value` | a node selector entry |
| `podAnnotations` | `key=value` | a pod annotation, whose value may itself contain `=` |
| `tolerations` | `key=value:Effect` | a toleration of the taint with that key, that exact value and that effect |
| `tolerations` | `key:Effect` | a toleration of the taint with that key and effect, whatever its value |

An effect is one of `NoSchedule`, `PreferNoSchedule` and `NoExecute`.

PGRO MUST log and skip a malformed entry, and MUST apply the remaining entries of its key.
PGRO MUST apply a change to the ConfigMap to the pods it creates afterwards, without restarting.

> [!NOTE]
> Rejecting a whole key for one malformed entry would return every pod to unconstrained scheduling.

## Application

PGRO MUST give the configured node selector entries, annotations and tolerations to every pod it creates: the pods of restore Jobs, of replica Deployments, and of every other Job that runs against a restore.
PGRO MUST NOT replace the value of a node selector key or an annotation key a pod already carries.
PGRO MUST add a configured toleration to a pod unless the pod already carries the same one.
