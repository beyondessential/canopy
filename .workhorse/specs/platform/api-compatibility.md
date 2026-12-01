---
id: API
---

# Public API compatibility

These requirements apply to every change to Canopy's public API, and not to its private API.

## Borrowed terms

| term | meaning |
| --- | --- |
| path, operation, schema, property, enumeration | As defined by the [OpenAPI Specification](https://spec.openapis.org/oas/latest.html). |
| breaking change, major version | As defined by [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html). |

## The definition

A change to the public API is compatible when the client crate generated from the public API's OpenAPI document after the change (see [APIC](api-client-crate.md)) is not a breaking change against the client crate generated from that document before the change, as `cargo-semver-checks` judges it.

A change to the public API MUST be compatible unless the break has been coordinated.
A coordinated break MUST raise the major version of the document and the client crate (see [APIC](api-client-crate.md#one-version-for-the-document-and-the-crate)).

## Breaking changes

Removing a path, an operation, a schema, a property or a variant of an enumeration is a break.
Making a request property required that was optional is a break.
Changing a property's type is a break, including widening the property to accept null.

Adding a path, an operation, a schema or an optional property is compatible.

> [!NOTE]
> Widening a property to accept null changes the shape of the field the generated crate declares, although the wire accepts strictly more than it did.

## Renaming a field

Canopy MUST rename a field of the public API by adding the new name and keeping the old name.
A response MUST carry both names for as long as the old name is supported.
Canopy MUST accept a request that carries either name alone.
The request's schema MUST NOT mark either name as required.
Canopy MUST refuse a request that carries both names, and MUST NOT resolve it by preferring one.

## Surfaces the definition does not reach

The keys Canopy returns inside a map are not part of the map's schema, so the definition does not judge the removal of a key.
A map's value type is generated into the client crate, and the definition judges it.
The reserved tags Canopy returns in the response to a status push are keys of such a map (see [STA](../public-server/statuses.md#response)).

Canopy MUST keep serving every key of a map that a public API response has carried.
Canopy MUST keep each such key populated.
Where the meaning of such a key has moved to another record or field, Canopy MUST derive the key's value from there.

> [!NOTE]
> A consumer reading a key of a map cannot tell a withdrawn key from an absent value.

The definition judges a method parameter of the client crate on the signature the crate declares, and not on the values a call site passes.
A parameter widened to accept any value convertible into a type is held to the rule in [APIC](api-client-crate.md#method-arguments), which the definition does not enforce.
