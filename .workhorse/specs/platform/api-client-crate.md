---
id: APIC
---

# Public API client crate

These requirements apply to `bes-canopy-api`, the Rust client crate Canopy publishes for its public API, and to the generator that produces it.

## Terminology

### Public API document

The OpenAPI document Canopy holds for its public API.

### Client crate

The published crate `bes-canopy-api`, generated from the public API document.

### Request type

The struct generated for one operation to carry the operation's query parameters and request body.

### Ledger

The generator's list of the methods published before their operation's request body could be expressed.

### Transport

The component a consumer supplies to send a request to Canopy and return the response.

## Borrowed terms

| term | meaning |
| --- | --- |
| operation, operation identifier, path, path item, parameter, request body, schema, reference, media type | As defined by the [OpenAPI Specification](https://spec.openapis.org/oas/latest.html). |
| major, minor and patch version | As defined by [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html). |
| dot segment, reserved character | As defined by [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986). |
| problem document | A problem details object as defined by [RFC 7807](https://www.rfc-editor.org/rfc/rfc7807). |

## Generation

The public API document MUST be held in Canopy's repository.
The generator MUST read nothing outside Canopy's repository.
The generated source MUST be committed to Canopy's repository in the same change as the change to the public API document that causes it.
The generator MUST produce an unchanged client crate from an unchanged public API document.

The generator MUST parse and format all the source it emits before writing it, whether that source is derived from a schema or written by the generator itself.
The generator MUST fail when source it emits does not parse.
The construction rule under [Generated types](#generated-types) MUST apply to every struct the generator emits.

## One version for the document and the crate

The public API document and the client crate MUST carry the same version.
The public API document declares the version, and the generator MUST write that version into the client crate.

The version describes the client crate's surface.
A change to the source the generator emits MUST raise the version as a change to the public API document does, including where the public API itself is unchanged.

A release MUST generate the client crate, then judge the change against the published client crate as [API](api-compatibility.md#the-definition) defines, and then record the resulting version in the public API document.

A compatible change MUST raise the minor or patch version.
A break MUST raise the major version.
The raise of the major version is the record of the coordination [API](api-compatibility.md#the-definition) requires.

## Typed operations

The client MUST have one method for each operation in the public API document, taking and returning types generated from the document's schemas.
A method's name MUST be derived from its operation's path.
Where one path is served by more than one verb, each method's name MUST also carry its verb.

A method MUST reach its operation through generated types, and MUST NOT carry an untyped JSON body.
The generator MUST fail on a schema it cannot express, and MUST NOT degrade the schema's operation to untyped JSON.
The generator MUST fail on a request body or a parameter it cannot express, and MUST NOT leave either off the method.
The generator MUST fail on an operation whose operation identifier has no Rust form.
The generator MUST fail on a parameter declared through a reference, and on a parameter carried in a location the client does not send.
A parameter a path item declares MUST reach every operation under that path item.

A schema that is a typed object carrying arbitrary further keys MUST generate a struct with its declared fields and a map holding the further keys.
The generated struct MUST send and read those further keys.
A schema that is a map with a declared value type MUST generate a map of that type.

## Method arguments

A method MUST take its operation's path parameters as arguments.
A method whose operation carries a JSON request body and no query parameter MUST take that body as one further argument, typed from the document's schema.
A method whose operation carries a query parameter, or a request body that is not JSON, MUST take everything beyond its path parameters in one request type.
A query parameter MUST be a field of the request type, and MUST NOT be a method argument.

> [!NOTE]
> Adding a query parameter to an operation then adds an optional field to a generated struct, which is compatible, where adding a method argument is a break.

A query parameter MUST be typed as the public API document describes it, and MUST NOT be typed as the text it becomes on the wire.
The client MUST encode a query parameter's value where it places the value in the query, so that a value carrying reserved characters reaches Canopy unchanged.
The client MUST leave a query parameter the caller has not set out of the request, and MUST NOT send it empty.

> [!NOTE]
> Canopy tells an absent parameter from an empty one.

The client MUST refuse a value for a path parameter that would decide which endpoint is called, and MUST NOT encode it.
The refused values are:

| value | effect on the request |
| --- | --- |
| a value containing `?`, `#`, `/` or `\` | reroutes the request, or puts parameters ahead of the caller's own |
| a value that is a dot segment (`.` or `..`) | resolves a path segment away |
| a value containing `%` | reaches a server that decodes before it resolves the path |
| an empty value | collapses a path segment |

> [!NOTE]
> Encoding such a value would change the bytes that every call already written puts on the wire.

The client MUST send a request body the public API document declares as other than JSON as the text or the bytes the caller passed, under the media type the document names.
The client MUST NOT compress such a request body.
The request type MUST let a caller leave that request body unset exactly where the public API document declares the body optional, except in the request type of a method the ledger holds, where the body MUST be optional.
The client MUST send a request body that is present and empty as a body, under its media type.
The client MUST send neither a body nor a media type for a request body left unset.

> [!NOTE]
> Canopy records a digest of such a body as it receives it, so the bytes Canopy digests have to be the bytes the caller passed.

A method the ledger holds MUST keep its published name and its published number of arguments.
A method the ledger holds MUST widen its last path parameter to accept its operation's request type, and MUST NOT gain an argument.
The widened parameter MUST accept every value the parameter it replaced accepted.
A call written against the published signature MUST compile unchanged and MUST send the request it sent before.
The request type of a method the ledger holds MUST NOT require anything beyond that path value.

> [!NOTE]
> The compatibility check judges the declared signature only (see [API](api-compatibility.md#surfaces-the-definition-does-not-reach)).
> A conversion declared from `&str` alone accepts a string literal and refuses the `&String` a call site more often holds, because deref coercion does not apply through a generic parameter.

The generator MUST fail on a ledger entry naming an operation the public API document does not carry.
The generator MUST fail on a ledger entry whose operation carries no request to widen into.

## Transport

The client crate MUST NOT depend on an HTTP client.
Every generated method MUST work over whichever transport the consumer supplies.

The client MUST hand a transport a request whose target is a path.
A transport MUST resolve the host, the scheme and the authentication itself.
A transport MUST return Canopy's response as given, including a response with an unsuccessful status.
A transport MUST report a failure to obtain any response as distinct from a response that reports failure.

> [!NOTE]
> Endpoints give particular statuses a meaning that only the client can read, so a transport that turned an unsuccessful status into its own failure would hide it.

## Unsuccessful responses

The client MUST turn a response with an unsuccessful status into an error carrying that status and the response body.
Where the body of a refusal is a problem document, the error's message MUST include the reason Canopy gave.
The message of an error for a server fault MUST carry the status and MUST NOT carry any of the body.
The error for a server fault MUST still carry the body.

## Generated types

A field holding a credential secret MUST be readable, and MUST NOT appear in debug output.
A field the public API document describes as a timestamp MUST be typed as a timestamp, and MUST NOT be typed as text.

Construction of a generated struct MUST name only the fields the caller sets.
Construction written before a struct's schema gained a field MUST keep working for a consumer that does not set that field.

The client crate MUST record the version and a digest of the public API document it was generated from.
