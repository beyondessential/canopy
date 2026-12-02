//! What a device presents to authenticate, and the keys it presents it with.
//!
//! Matching a request to the principal that holds the credential it presents is
//! [`crate::access`]'s; this is the means of reading a client certificate out of
//! the ingress's header, proving possession of a key, and making one.

pub mod keygen;
pub mod mtls;
pub mod pop;
