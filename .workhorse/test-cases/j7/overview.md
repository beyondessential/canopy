# Test cases: remove domain list from claim form

## Claim form

- [x] A group's claim form offers the Domain field without listing any managed zone (verifies spec: DOM)
- [x] A claim outside every managed zone is refused without listing the zones (verifies spec: DOM)

## DNS zones settings

- [x] Each configured zone is listed with its apex and provider zone ID, with no Role column when no zone has a role (verifies spec: DOM)
- [x] A zone reached through another account shows the role Canopy assumes, and one without a role reads as Canopy's own (verifies spec: DOM)
- [x] No configured zones reads as such, with no empty table (verifies spec: DOM)
- [x] A malformed zone configuration is reported with its reason, not as having no zones (verifies spec: DOM)
- [x] The zones endpoint returns each zone's role and the configuration's parse problem (verifies spec: DOM)
- [x] The page is reached from the settings sidebar
