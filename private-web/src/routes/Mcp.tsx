import { Typography } from "@mui/material";
import { usePageTitle } from "../hooks/usePageTitle";

/** The fleet query interface, browsed and called from the operator interface.
 * spec: MCP#in-the-operator-interface */
export default function Mcp() {
	usePageTitle("MCP");
	return (
		<Typography variant="h4" component="h1">
			MCP
		</Typography>
	);
}
