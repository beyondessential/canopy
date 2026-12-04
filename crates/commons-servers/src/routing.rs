//! What a request's method means to the declarations the surface carries.

use axum::http::Method;

/// The method whose declaration governs a request.
///
/// axum serves a `HEAD` request from the route's `GET` handler, so a surface
/// that declares only `GET` still runs that handler for a `HEAD`. Every
/// declaration read back from the OpenAPI document — the permission a route
/// needs, the actions it audits, the grade it requires — is written against the
/// method the document names, so a `HEAD` is held to what the `GET` declares
/// rather than passing as a method the surface does not serve.
// spec: ACC#requests
pub fn declaring_method(method: &Method) -> Method {
	if method == Method::HEAD {
		Method::GET
	} else {
		method.clone()
	}
}
