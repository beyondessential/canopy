# C7 test cases

## Where sign-in is offered

- [x] A live Tamanu facility on a box whose key has authenticated over mutual TLS, with its reporter's key held, offers sign-in at its HTTPS public address and at its tailnet address (verifies spec: TSI)
- [x] A public address over plain HTTP offers no sign-in, and its tailnet address still does (verifies spec: TSI)
- [x] A Tamanu its reporter has not named, or on a box whose key has never authenticated, offers no sign-in (verifies spec: TSI)
- [x] The key chosen is the active one that last authenticated, never an inactive key or a provisioned one never presented (verifies spec: TSI)
- [x] A source declaring `tamanu-sign-in` makes sign-in offered; withdrawing it by a push without the list stops it (verifies spec: STA, TSI)
- [x] The projects view shows Sign in beside each address of a Tamanu that declares it, and none beside one that does not (verifies spec: PRJ, TSI)
- [x] In the projects view Sign in sits in front of the address, and a column's addresses line up whether or not each row offers it (verifies spec: PRJ)
- [x] A browser set for testing shows Sign in where no source declares it (verifies spec: TSI)
- [x] A caller below the PM level is shown no Sign in, in the projects view or on an application's page (verifies spec: ADM, TSI)
- [x] An application's page shows Sign in beside its link where it is offered, and not otherwise (verifies spec: SVC, TSI)
- [x] A capabilities value that is not a list of names is refused (verifies spec: STA)

## Signing in

- [x] A PM is issued a sign-in address at the origin chosen, path dropped and host lowercased (verifies spec: TSI)
- [x] The token opens only with the box's key, and carries a signature by the identity provider's key, type `canopy-sign-in+jwt`, the issuer, `person:<login>`, the origin, the reporter's key and type, and a one-minute life (verifies spec: TSI)
- [x] Choosing sign-in opens the address in a new tab; a refusal closes the tab and says why where it was chosen, as the reason alone (verifies spec: TSI)
- [x] With pop-ups blocked, choosing sign-in says so and issues no token (verifies spec: TSI)
- [x] A caller below the PM level is refused (verifies spec: ADM, TSI)
- [x] A person, or a Tamanu, at its limit is refused as rate limited (verifies spec: TSI)
- [x] Sign-ins made at once one below a limit let exactly one through (verifies spec: TSI)
- [x] Reaching a limit raises the self-alert naming who and what, a Tamanu by the name its latest sign-in recorded, and it clears once the window has passed (verifies spec: SELF, TSI)

## Recording

- [x] Each issuance is in the audit log with its identifier, signing key, expiry, origin and subject, and never the token (verifies spec: TSI)
- [x] Sign-in tokens count towards their signing key's figures beside identity tokens (verifies spec: IDP)

## Device API

- [x] Authenticating over mutual TLS notes the key, at most once a minute (verifies spec: TSI)
- [x] `GET /machines/self` names the issuer the instance signs as (verifies spec: TSI)
