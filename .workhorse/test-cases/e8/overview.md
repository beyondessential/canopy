# Post-quantum recovery escrow recipients

## Parsing the recipient set

- [x] A set of post-quantum keys encrypts so that any one of their identities decrypts it (verifies spec: ESC)
- [x] A set of classic keys still encrypts and decrypts (verifies spec: ESC)
- [x] A set holding both kinds is refused (verifies spec: ESC)
- [x] An empty or malformed list is refused

## Recovery vault page

- [x] The status reports a post-quantum set as post-quantum, and a classic set as not (verifies spec: ESC)
- [x] The ceremony round-trips against a post-quantum set (verifies spec: ESC)
- [x] A post-quantum set shows the Post-quantum chip, each key by its ends, and a copy button (verifies spec: ESC)
- [x] A configured but unreadable set shows why it could not be read, not that it is unset (verifies spec: ESC)
- [x] A classic set shows the Classic chip and its keys in full, with no alert raised (verifies spec: ESC)
