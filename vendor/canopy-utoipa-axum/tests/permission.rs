//! CANOPY FORK tests: the `needs(...)` clause on a `routes!` entry must land in
//! the generated OpenAPI document as an operation extension, since that
//! extension is the single place the permission a handler needs is written (see
//! the ACC spec).

use canopy_utoipa_axum::{router::OpenApiRouter, routes, PERMISSION_EXTENSION};

#[utoipa::path(post, path = "/read")]
async fn read() {}

#[utoipa::path(post, path = "/write")]
async fn write() {}

#[utoipa::path(post, path = "/open")]
async fn open() {}

#[utoipa::path(post, path = "/anonymous")]
async fn anonymous() {}

#[utoipa::path(post, path = "/bound")]
async fn bound() {}

#[utoipa::path(post, path = "/unbound")]
async fn unbound() {}

#[utoipa::path(post, path = "/device")]
async fn device() {}

fn need_of(api: &utoipa::openapi::OpenApi, path: &str) -> String {
    api.paths
        .paths
        .get(path)
        .expect("path is registered")
        .post
        .as_ref()
        .expect("path has a post operation")
        .extensions
        .as_ref()
        .expect("operation carries extensions")
        .get(PERMISSION_EXTENSION)
        .expect("operation carries the permission extension")
        .as_str()
        .expect("the permission is a string")
        .to_owned()
}

#[test]
fn each_form_lands_on_its_operation() {
    let api = OpenApiRouter::<()>::new()
        .routes(routes!(read_only, silent, needs(MaintenanceWindows: Read): read))
        .routes(routes!(write, silent, needs(MaintenanceWindows: Write): write))
        .routes(routes!(read_only, silent, needs(open): open))
        .routes(routes!(public, silent, needs(anonymous): anonymous))
        .routes(routes!(public, silent, needs(BackupRuns: Write, bound): bound))
        .routes(routes!(public, silent, needs(RestoreReplicaWork: Write, unbound): unbound))
        .routes(routes!(public, silent, needs(DnsNames: Write): device))
        .into_openapi();

    assert_eq!(need_of(&api, "/read"), "maintenance_windows:read");
    assert_eq!(need_of(&api, "/write"), "maintenance_windows:write");
    assert_eq!(need_of(&api, "/open"), "open");
    assert_eq!(need_of(&api, "/anonymous"), "anonymous");
    assert_eq!(need_of(&api, "/bound"), "backup_runs:write:bound");
    assert_eq!(
        need_of(&api, "/unbound"),
        "restore_replica_work:write:unbound"
    );
    assert_eq!(need_of(&api, "/device"), "dns_names:write");
}

#[test]
fn the_extension_key_is_an_openapi_extension() {
    assert!(PERMISSION_EXTENSION.starts_with("x-"));
}
