import {
	Box,
	Collapse,
	IconButton,
	List,
	ListItem,
	ListItemButton,
	ListItemText,
	Typography,
} from "@mui/material";
import ExpandLessIcon from "@mui/icons-material/ExpandLess";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import { useEffect, useState } from "react";
import { Link, NavLink, useLocation } from "react-router-dom";
import type { Noun, Verb } from "../types";
import { usePermissionsStatus } from "../hooks/usePermissions";
import { PRIVATE_API_DOCS, publicApiDocs } from "../lib/queryAddresses";
import { HomeToggle } from "./HomeToggle";
import { SafetyModeBand } from "./SafetyModeControl";

/** Whether `pathname` is `path` or somewhere beneath it. */
function under(path: string) {
	return (pathname: string) =>
		pathname === path || pathname.startsWith(`${path}/`);
}

interface NavPage {
	label: string;
	to: string;
	current: (pathname: string) => boolean;
	/** The permission a caller must hold to be shown the page. */
	needs?: [Noun, Verb];
	href?: undefined;
}

/** A page outside this interface, opened in a new tab. */
interface ExternalPage {
	label: string;
	href: string;
}

interface NavGroup {
	heading?: string;
	pages: (NavPage | ExternalPage)[];
}

export interface NavSection {
	label: string;
	to: string;
	groups?: NavGroup[];
}

function page(label: string, to: string, needs?: [Noun, Verb]): NavPage {
	return { label, to, current: under(to), needs };
}

const SECTIONS: NavSection[] = [
	{ label: "Status", to: "/status" },
	{
		label: "Incidents",
		to: "/incidents",
		groups: [
			{
				pages: [
					{
						label: "Incidents",
						to: "/incidents",
						// An incident's own page is reached from the list.
						current: (pathname) =>
							under("/incidents")(pathname) &&
							!under("/incidents/memory")(pathname),
					},
					page("Memory", "/incidents/memory"),
				],
			},
		],
	},
	{
		label: "Fleet",
		to: "/fleet",
		// No ungrouped page: a machine is created in a group and an application
		// takes its machine's, so there is nothing left for that listing to list.
		// spec: FLT
		groups: [
			{
				pages: [
					{
						label: "Groups",
						to: "/fleet",
						// Everything the fleet holds is reached from its groups.
						current: (pathname) =>
							under("/fleet")(pathname) &&
							!under("/fleet/pm")(pathname) &&
							!under("/fleet/archived")(pathname) &&
							!under("/fleet/figures")(pathname),
					},
					page("Projects", "/fleet/pm"),
					page("Archived", "/fleet/archived"),
					page("Figures", "/fleet/figures"),
				],
			},
		],
	},
	{ label: "Versions", to: "/versions" },
	{ label: "Upgrades", to: "/upgrades" },
	{
		label: "Vulnerabilities",
		to: "/vulnerabilities",
		groups: [
			{
				pages: [
					{
						label: "Items",
						to: "/vulnerabilities",
						// Everything but the sources page is reached from the list.
						current: (pathname) =>
							under("/vulnerabilities")(pathname) &&
							!under("/vulnerabilities/sources")(pathname),
					},
					page("Sources", "/vulnerabilities/sources"),
				],
			},
		],
	},
	{ label: "Maintenance", to: "/maintenance" },
	{
		label: "Devices",
		to: "/devices",
		groups: [
			{
				pages: [
					{
						label: "Search",
						to: "/devices",
						current: (pathname) => pathname === "/devices",
					},
					page("All devices", "/devices/all"),
				],
			},
		],
	},
	{ label: "Bestool", to: "/bestool" },
	{
		label: "Settings",
		to: "/settings",
		groups: [
			{
				heading: "Access",
				pages: [
					page("Principals", "/settings/access/principals", ["principals", "read"]),
					page("Roles", "/settings/access/roles", ["roles", "read"]),
					page("Tailnet grants", "/settings/access/tailnet-grants", ["grants", "read"]),
					page("Machine grants", "/settings/access/machine-grants", ["grants", "read"]),
					page("Query permissions", "/settings/access/query", ["principals", "read"]),
					page("Certificate authority", "/settings/certificate-authority"),
					page("DNS zones", "/settings/dns-zones"),
					page("Identity provider", "/settings/identity-provider"),
					page("Audit log", "/settings/audit-log", ["audit_log", "read"]),
				],
			},
			{
				heading: "Monitoring",
				pages: [
					page("Healthchecks", "/settings/healthchecks"),
					page("Clusters", "/settings/clusters"),
				],
			},
			{
				heading: "Backups",
				pages: [
					page("Backup defaults", "/settings/backup-defaults"),
					page("Recovery vault", "/settings/recovery"),
					page("Restore consumers", "/settings/restore-consumers"),
				],
			},
		],
	},
];

/** The Query section, given whether Canopy has a read-only database connection
 * for the SQL playground and where its internet-facing address is, if
 * anywhere. spec: QRY#placement */
function querySection(
	sqlAvailable: boolean,
	publicUrl: string | null,
): NavSection {
	return {
		label: "Query",
		to: "/query",
		groups: [
			{
				// The heading lands on the overview, so it has no entry of its own.
				pages: [
					...(sqlAvailable
						? [page("SQL", "/query/sql", ["sql_playground", "read"])]
						: []),
					page("MCP", "/query/mcp"),
					{ label: "API", href: PRIVATE_API_DOCS },
					...(publicUrl
						? [{ label: "Public API", href: publicApiDocs(publicUrl) }]
						: []),
				],
			},
		],
	};
}

/** The sections offered, given what the Query section can reach. */
export function navSections({
	sqlAvailable,
	publicUrl,
}: {
	sqlAvailable: boolean;
	publicUrl: string | null;
}): NavSection[] {
	return [...SECTIONS, querySection(sqlAvailable, publicUrl)];
}

/** The first of a section's pages the caller is shown, which is where the
 * section itself lands, found among the sections the sidebar offers. */
export function firstPage(
	sections: NavSection[],
	sectionTo: string,
	can: (noun: Noun, verb: Verb) => boolean,
): string {
	const section = sections.find((s) => s.to === sectionTo);
	const visible = section?.groups
		?.flatMap((group) => group.pages)
		.find(
			(p): p is NavPage =>
				p.href === undefined && (!p.needs || can(...p.needs)),
		);
	return visible?.to ?? sectionTo;
}

/** The Canopy mark and name, linking home. */
export function Brand() {
	return (
		<Box
			component={NavLink}
			to="/"
			sx={{
				display: "flex",
				alignItems: "center",
				gap: 1,
				color: "primary.main",
				textDecoration: "none",
			}}
		>
			<Box
				component="img"
				src="/favicon.svg"
				alt=""
				aria-hidden
				sx={{ height: 24, width: 24 }}
			/>
			<Typography variant="h6" component="span">
				Canopy
			</Typography>
		</Box>
	);
}

/** The number of open incidents, beside wherever Incidents is offered. */
export function IncidentCount({
	count,
	colour = "error",
}: {
	count: number;
	colour?: "error" | "warning";
}) {
	return (
		<Box
			component="span"
			sx={{
				ml: "auto",
				minWidth: 20,
				height: 20,
				px: 0.75,
				borderRadius: "10px",
				bgcolor: `${colour}.main`,
				color: `${colour}.contrastText`,
				fontSize: "0.75rem",
				lineHeight: "20px",
				textAlign: "center",
			}}
		>
			{count}
		</Box>
	);
}

const pageSx = { borderRadius: 1, py: 0.5, px: 2, mt: "2px" } as const;

function SectionPages({
	section,
	onNavigate,
}: {
	section: NavSection;
	onNavigate?: () => void;
}) {
	const { pathname } = useLocation();
	const { can } = usePermissionsStatus();

	return (
		<Box
			role="group"
			aria-label={`${section.label} pages`}
			sx={{ pl: 1.5, mt: 0.25, mb: 1 }}
		>
			{section.groups?.map((group, index) => {
				const pages = group.pages.filter(
					(p) => p.href !== undefined || !p.needs || can(...p.needs),
				);
				return (
					<Box key={group.heading ?? index}>
						{group.heading && (
							<Typography
								variant="overline"
								component="h3"
								color="text.secondary"
								sx={{
									display: "block",
									px: 2,
									pt: index === 0 ? 0.5 : 1.5,
									pb: 0.25,
									fontSize: "0.6875rem",
									fontWeight: 500,
									lineHeight: 1.66,
								}}
							>
								{group.heading}
							</Typography>
						)}
						<List dense disablePadding>
							{pages.map((p) => {
								if (p.href !== undefined) {
									return (
										<ListItemButton
											key={p.href}
											component="a"
											href={p.href}
											target="_blank"
											rel="noopener"
											sx={pageSx}
										>
											<ListItemText
												primary={
													<>
														{p.label}{" "}
														<OpenInNewIcon
															sx={{ fontSize: "1em", verticalAlign: "-0.125em" }}
														/>
													</>
												}
												sx={{ my: 0 }}
											/>
										</ListItemButton>
									);
								}
								const current = p.current(pathname);
								return (
									<ListItemButton
										key={p.to}
										component={Link}
										to={p.to}
										onClick={onNavigate}
										selected={current}
										aria-current={current ? "page" : undefined}
										sx={{
											...pageSx,
											"&.Mui-selected": { color: "primary.main" },
										}}
									>
										<ListItemText
											primary={p.label}
											slotProps={{
												primary: {
													sx: { fontWeight: current ? 500 : undefined },
												},
											}}
											sx={{ my: 0 }}
										/>
									</ListItemButton>
								);
							})}
						</List>
					</Box>
				);
			})}
		</Box>
	);
}

const sectionSx = {
	borderRadius: 1,
	py: 0.75,
	px: 2,
	color: "text.secondary",
	fontWeight: 500,
} as const;

/**
 * Every section of the surface, the current section's pages beneath it, and
 * the mode control across the foot.
 */
export function AppSidebar({
	sections,
	externalLinks,
	openIncidents,
	needsTriage,
	showModeBand,
	onNavigate,
}: {
	sections: NavSection[];
	externalLinks: Array<{ label: string; href: string }>;
	openIncidents: number;
	/** How many vulnerabilities need triage. */
	needsTriage: number;
	showModeBand: boolean;
	onNavigate?: () => void;
}) {
	const { pathname } = useLocation();
	const currentSection = sections.find((s) => under(s.to)(pathname))?.to;

	// Sections opened or closed by hand. The current section is open unless
	// closed; arriving in a section opens it again.
	const [toggled, setToggled] = useState<Record<string, boolean>>({});
	useEffect(() => {
		if (!currentSection) return;
		setToggled((was) => {
			if (!(currentSection in was)) return was;
			const { [currentSection]: _, ...rest } = was;
			return rest;
		});
	}, [currentSection]);

	return (
		<Box sx={{ display: "flex", flexDirection: "column", height: "100%" }}>
			<Box
				sx={{
					display: "flex",
					alignItems: "center",
					justifyContent: "space-between",
					pl: 3,
					pr: 1,
					py: 1.5,
				}}
			>
				<Brand />
				<HomeToggle />
			</Box>
			<Box
				component="nav"
				aria-label="Main"
				sx={{ flex: 1, minHeight: 0, overflowY: "auto", p: 1 }}
			>
				<List disablePadding>
					{sections.map((section) => {
						const current = section.to === currentSection;
						const expanded = toggled[section.to] ?? current;
						// A heading is the current page where it lands on a page
						// none of its entries stand for, such as the Query overview.
						const headingCurrent =
							pathname === section.to &&
							!section.groups?.some((group) =>
								group.pages.some(
									(p) => p.href === undefined && p.current(pathname),
								),
							);
						return (
							<Box component="li" key={section.to} sx={{ listStyle: "none" }}>
								<ListItem
									component="div"
									disablePadding
									secondaryAction={
										section.groups && (
											<IconButton
												size="small"
												edge="end"
												aria-label={`${expanded ? "Collapse" : "Expand"} ${section.label}`}
												aria-expanded={expanded}
												onClick={() =>
													setToggled((was) => ({
														...was,
														[section.to]: !expanded,
													}))
												}
											>
												{expanded ? (
													<ExpandLessIcon fontSize="small" />
												) : (
													<ExpandMoreIcon fontSize="small" />
												)}
											</IconButton>
										)
									}
								>
									<ListItemButton
										component={Link}
										to={section.to}
										onClick={onNavigate}
										aria-current={headingCurrent ? "page" : undefined}
										sx={{
											...sectionSx,
											...(current && { color: "secondary.main" }),
										}}
									>
										{section.label}
										{section.to === "/incidents" && openIncidents > 0 && (
											<IncidentCount count={openIncidents} />
										)}
										{section.to === "/vulnerabilities" && needsTriage > 0 && (
											<IncidentCount count={needsTriage} colour="warning" />
										)}
									</ListItemButton>
								</ListItem>
								{section.groups && (
									<Collapse in={expanded} unmountOnExit>
										<SectionPages section={section} onNavigate={onNavigate} />
									</Collapse>
								)}
							</Box>
						);
					})}
					{externalLinks.map(({ label, href }, index) => (
						<Box
							component="li"
							key={label}
							sx={{ listStyle: "none", mt: index === 0 ? 1 : 0 }}
						>
							<ListItemButton
								component="a"
								href={href}
								target="_blank"
								rel="noopener"
								sx={{ ...sectionSx, gap: 0.5 }}
							>
								{label}
								<OpenInNewIcon sx={{ fontSize: "1em" }} />
							</ListItemButton>
						</Box>
					))}
				</List>
			</Box>
			{showModeBand && <SafetyModeBand />}
		</Box>
	);
}
