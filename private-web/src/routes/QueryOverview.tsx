import {
	Box,
	Link,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableContainer,
	TableHead,
	TableRow,
	Typography,
} from "@mui/material";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import { Link as RouterLink } from "react-router-dom";
import { useCan } from "../hooks/usePermissions";
import { usePageTitle } from "../hooks/usePageTitle";
import {
	OPERATOR_MCP_PATH,
	PRIVATE_API_DOCS,
	publicApiDocs,
	publicMcp,
} from "../lib/queryAddresses";

/** Where an interface is reached: a web address, or a place it has none. */
type Address = { url: string } | { place: string };

type Destination = { label: string; to: string } | { label: string; href: string };

interface QueryInterface {
	name: string;
	purpose: string;
	addresses: Address[];
	/** Kinds of credential, as ACC names them. spec: ACC#credentials */
	credentials: string[];
	link: Destination | null;
}

/** Every interface Canopy can be queried through, with where it is reached and
 * what it authenticates by. spec: QRY#overview-page */
export default function QueryOverview({
	sqlAvailable,
	publicUrl,
}: {
	sqlAvailable: boolean;
	publicUrl: string | null;
}) {
	usePageTitle("Query");
	const canSql = useCan("sql_playground", "read");
	const origin = window.location.origin;

	const interfaces: QueryInterface[] = [
		{
			name: "Operator API",
			purpose: "Everything this interface does",
			addresses: [{ url: `${origin}/api` }],
			credentials: ["Tailnet login"],
			link: { label: "API docs", href: PRIVATE_API_DOCS },
		},
		...(sqlAvailable && canSql
			? [
					{
						name: "SQL",
						purpose: "Read-only queries on Canopy's database",
						addresses: [{ place: "In this interface" }],
						credentials: ["Tailnet login"],
						link: { label: "SQL", to: "/query/sql" },
					},
				]
			: []),
		{
			name: "MCP",
			purpose: "Fleet queries for AI agents",
			addresses: [
				{ url: `${origin}${OPERATOR_MCP_PATH}` },
				...(publicUrl ? [{ url: publicMcp(publicUrl) }] : []),
			],
			credentials: ["Tailnet login", "Bearer token of a fleet query agent"],
			link: { label: "MCP", to: "/query/mcp" },
		},
		{
			name: "Device API",
			purpose: "Machines, clusters and CI",
			addresses: [
				...(publicUrl ? [{ url: publicUrl }] : []),
				{ place: "On the tailnet" },
			],
			credentials: [
				"Enrolled key, by mutual TLS",
				"GitHub Actions claim",
				"Tailnet node or tailnet tag",
			],
			link: publicUrl
				? { label: "Public API docs", href: publicApiDocs(publicUrl) }
				: null,
		},
	];

	return (
		<Stack spacing={3}>
			<Typography variant="h4" component="h1">
				Query
			</Typography>
			<TableContainer component={Paper} variant="outlined">
				<Table size="small">
					<TableHead>
						<TableRow>
							<TableCell>Interface</TableCell>
							<TableCell>Address</TableCell>
							<TableCell>Authenticates by</TableCell>
							<TableCell />
						</TableRow>
					</TableHead>
					<TableBody>
						{interfaces.map((row) => (
							<TableRow
								key={row.name}
								sx={{
									verticalAlign: "top",
									"&:last-child td": { borderBottom: 0 },
								}}
							>
								<TableCell>
									{row.name}
									<Typography
										variant="caption"
										color="text.secondary"
										sx={{ display: "block" }}
									>
										{row.purpose}
									</Typography>
								</TableCell>
								<TableCell>
									{row.addresses.map((address) =>
										"url" in address ? (
											<Box
												key={address.url}
												sx={{ fontFamily: "monospace", wordBreak: "break-all" }}
											>
												{address.url}
											</Box>
										) : (
											<Box key={address.place} sx={{ color: "text.secondary" }}>
												{address.place}
											</Box>
										),
									)}
								</TableCell>
								<TableCell>
									{row.credentials.map((credential) => (
										<Box key={credential}>{credential}</Box>
									))}
								</TableCell>
								<TableCell align="right" sx={{ whiteSpace: "nowrap" }}>
									{row.link && <InterfaceLink destination={row.link} />}
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
			</TableContainer>
		</Stack>
	);
}

function InterfaceLink({ destination }: { destination: Destination }) {
	const sx = { fontWeight: 500 } as const;
	if ("to" in destination) {
		return (
			<Link component={RouterLink} to={destination.to} underline="hover" sx={sx}>
				{destination.label}
			</Link>
		);
	}
	return (
		<Link
			href={destination.href}
			target="_blank"
			rel="noopener"
			underline="hover"
			sx={{ ...sx, display: "inline-flex", alignItems: "center", gap: 0.5 }}
		>
			{destination.label}
			<OpenInNewIcon fontSize="inherit" />
		</Link>
	);
}
