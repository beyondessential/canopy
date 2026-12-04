//! Every route on the operator surface and the device API declares the
//! permission it needs, and names a noun of the catalogue and a verb it accepts.

use canopy_utoipa_axum::{PERMISSION_EXTENSION, router::OpenApiRouter};
use database::access::catalogue::{Noun, Verb};
use utoipa::OpenApi;

// spec: ACC#requests
#[test]
fn every_route_declares_a_permission_the_catalogue_holds() {
	let (_, private) = OpenApiRouter::with_openapi(private_server::openapi::ApiDoc::openapi())
		.merge(private_server::fns::routes())
		.split_for_parts();
	let (_, public) = OpenApiRouter::with_openapi(public_server::openapi::ApiDoc::openapi())
		.merge(public_server::routes())
		.split_for_parts();

	for (surface, spec) in [("operator", &private), ("device", &public)] {
		let mut declared = 0;
		for (path, item) in &spec.paths.paths {
			for operation in [&item.get, &item.put, &item.post, &item.delete, &item.patch]
				.into_iter()
				.flatten()
			{
				let need = operation
					.extensions
					.as_ref()
					.and_then(|extensions| extensions.get(PERMISSION_EXTENSION))
					.and_then(|need| need.as_str())
					.unwrap_or_else(|| panic!("{surface} {path} declares no permission"));
				declared += 1;
				if need == "open" || need == "anonymous" {
					continue;
				}

				let mut parts = need.split(':');
				let (noun, verb, binding) = (parts.next(), parts.next(), parts.next());
				let noun = noun.and_then(Noun::from_name).unwrap_or_else(|| {
					panic!("{surface} {path} names a noun the catalogue lacks: {need}")
				});
				let verb = verb
					.and_then(Verb::from_name)
					.unwrap_or_else(|| panic!("{surface} {path} names no verb: {need}"));
				assert!(
					noun.accepts(verb),
					"{surface} {path}: {noun} does not accept {verb}"
				);
				match binding {
					None => {}
					Some("bound" | "unbound") => {
						assert_eq!(surface, "device", "{path} says whom it acts for")
					}
					Some(other) => panic!("{surface} {path}: unknown binding {other}"),
				}
			}
		}
		assert!(declared > 0, "the {surface} surface declares routes");
	}
}
