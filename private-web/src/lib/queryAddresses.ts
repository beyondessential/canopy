// Where Canopy's query interfaces are reached. spec: QRY

/** The private API's documentation, on this interface's own origin. */
export const PRIVATE_API_DOCS = "/api/docs";

/** The operator path of the fleet query interface, on this interface's own
 * origin. */
export const OPERATOR_MCP_PATH = "/api/mcp";

/** A path on the internet-facing address, whether or not it ends in a slash. */
export function publicAddress(publicUrl: string, path: string): string {
	return `${publicUrl.replace(/\/+$/, "")}${path}`;
}

/** The public API's documentation, which documents the device API. */
export function publicApiDocs(publicUrl: string): string {
	return publicAddress(publicUrl, "/api/docs");
}

/** The internet-facing path of the fleet query interface. */
export function publicMcp(publicUrl: string): string {
	return publicAddress(publicUrl, "/mcp");
}
