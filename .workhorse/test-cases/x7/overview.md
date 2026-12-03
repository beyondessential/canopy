# Identity tokens naming an application by key

- [x] Two applications of one type on a machine, under different keys: each key gets a token naming its own application (verifies spec: IDT)
- [x] `application_type` without `application_key`, and the reverse: refused as bad request, nothing audited (verifies spec: IDT)
- [x] A device over the rate limit sending half a pair is refused as rate limited (verifies spec: IDT)
- [x] A key Canopy holds for an application of another type: subject not found (verifies spec: IDT)
- [x] A key Canopy does not hold, beside an unkeyed application of that type: subject not found, and the application stays unkeyed (verifies spec: IDT)
- [x] A held key is matched exactly, on the caller's machine only, and not on an archived application (verifies spec: IDT)
- [x] A request with neither member still names the machine (verifies spec: IDT)
