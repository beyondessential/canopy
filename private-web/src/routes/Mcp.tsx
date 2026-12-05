import {
	Alert,
	Box,
	Button,
	Chip,
	LinearProgress,
	List,
	ListItemButton,
	ListSubheader,
	Paper,
	Stack,
	Tab,
	Tabs,
	TextField,
	Typography,
} from "@mui/material";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import CopyButton from "../components/CopyButton";
import { GradedAction, modePalette } from "../components/GradedAction";
import JsonView, { type LinkOf } from "../components/JsonView";
import Markdown from "../components/Markdown";
import SchemaForm from "../components/SchemaForm";
import { usePageTitle } from "../hooks/usePageTitle";
import { usePermissionsStatus } from "../hooks/usePermissions";
import { missingRequired } from "../lib/jsonSchema";
import {
	type McpPrompt,
	type McpPromptResult,
	McpRefusal,
	type McpServerInfo,
	type McpTool,
	callTool,
	getPrompt,
	initialize,
	listPrompts,
	listTools,
	needsOf,
	promptSchema,
	resultData,
	writes,
} from "../lib/mcp";
import {
	type AddressRead,
	type Choice,
	readAddress,
	writeAddress,
} from "../lib/mcpAddress";
import { type RecordKind, recordLink } from "../lib/resultLinks";

/** The fleet query interface, browsed and called from the operator interface.
 * spec: MCP#in-the-operator-interface */
export default function Mcp() {
	usePageTitle("MCP");
	const [tab, setTab] = useState<"tools" | "connect">("tools");
	return (
		<Box>
			<Tabs
				value={tab}
				onChange={(_, next) => setTab(next)}
				sx={{ borderBottom: 1, borderColor: "divider", mb: 3 }}
			>
				<Tab label="Tools" value="tools" id="mcp-tab-tools" aria-controls="mcp-tools" />
				<Tab
					label="Connect"
					value="connect"
					id="mcp-tab-connect"
					aria-controls="mcp-connect"
				/>
			</Tabs>
			{tab === "tools" ? (
				<Box role="tabpanel" id="mcp-tools" aria-labelledby="mcp-tab-tools">
					<ToolsTab />
				</Box>
			) : (
				<Box role="tabpanel" id="mcp-connect" aria-labelledby="mcp-tab-connect" />
			)}
		</Box>
	);
}

interface Listing {
	info: McpServerInfo;
	tools: McpTool[];
	prompts: McpPrompt[];
}

type ListingState =
	| { status: "loading" }
	| { status: "ok"; listing: Listing }
	| { status: "error"; error: Error };

/** What the operator path offers: its instructions, tools and prompts. */
function useListing(): ListingState {
	const [state, setState] = useState<ListingState>({ status: "loading" });
	useEffect(() => {
		const controller = new AbortController();
		Promise.all([
			initialize(controller.signal),
			listTools(controller.signal),
			listPrompts(controller.signal),
		])
			.then(([info, tools, prompts]) =>
				setState({
					status: "ok",
					listing: {
						info,
						tools: [...tools].sort((a, b) => a.name.localeCompare(b.name)),
						prompts: [...prompts].sort((a, b) => a.name.localeCompare(b.name)),
					},
				}),
			)
			.catch((error: unknown) => {
				if (controller.signal.aborted) return;
				setState({
					status: "error",
					error: error instanceof Error ? error : new Error(String(error)),
				});
			});
		return () => controller.abort();
	}, []);
	return state;
}

type Selected = { kind: "instructions" } | Choice;

/** What the page shows: the choice, its form's arguments, and what opening
 * the address could not show. */
interface View {
	selected: Selected | null;
	args: Record<string, unknown>;
	notice: AddressRead | null;
}

/** The view an address opens: its tool or prompt with its arguments, or, where
 * it names none, the instructions or else the first tool. Nothing is called.
 * spec: MCP#calling-a-tool */
function fromAddress(params: URLSearchParams, listing: Listing, instructions: boolean): View {
	const read = readAddress(params, listing.tools, listing.prompts);
	const fallback: Selected | null = instructions
		? { kind: "instructions" }
		: listing.tools[0]
			? { kind: "tool", name: listing.tools[0].name }
			: null;
	return {
		selected: read.chosen ?? (read.unknown ? null : fallback),
		args: read.args,
		notice: read.unknown || read.dropped.length > 0 || read.unreadable ? read : null,
	};
}

function ToolsTab() {
	const state = useListing();
	if (state.status === "loading") return <LinearProgress />;
	if (state.status === "error") return <Alert severity="error">{state.error.message}</Alert>;
	return <Browser listing={state.listing} />;
}

function WriteChip() {
	return <Chip size="small" variant="outlined" color={modePalette("write")} label="write" />;
}

function Browser({ listing }: { listing: Listing }) {
	const instructions = listing.info.instructions?.trim() || null;
	const [params, setParams] = useSearchParams();
	const search = params.toString();
	const [view, setView] = useState(() => fromAddress(params, listing, instructions !== null));
	const { selected, args } = view;

	// The address follows the view, and the view follows an address it did not
	// write, such as one opened from a link while the page is open.
	const written = useRef(search);
	useEffect(() => {
		if (search === written.current) return;
		written.current = search;
		setView(fromAddress(new URLSearchParams(search), listing, instructions !== null));
	}, [search, listing, instructions]);
	const show = (next: View) => {
		setView(next);
		const address = writeAddress(
			next.selected && next.selected.kind !== "instructions" ? next.selected : null,
			next.args,
		);
		written.current = address.toString();
		setParams(address, { replace: true });
	};
	const setSelected = (next: Selected) => show({ selected: next, args: {}, notice: null });
	const setArgs = (next: Record<string, unknown>) => show({ ...view, args: next });
	const [filter, setFilter] = useState("");
	const term = filter.trim().toLowerCase();
	const tools = listing.tools.filter((tool) => tool.name.toLowerCase().includes(term));
	const prompts = listing.prompts.filter((prompt) =>
		prompt.name.toLowerCase().includes(term),
	);

	const isSelected = (kind: Selected["kind"], name?: string) =>
		selected?.kind === kind && (name === undefined || ("name" in selected && selected.name === name));

	const tool =
		selected?.kind === "tool"
			? listing.tools.find((candidate) => candidate.name === selected.name)
			: undefined;
	const prompt =
		selected?.kind === "prompt"
			? listing.prompts.find((candidate) => candidate.name === selected.name)
			: undefined;

	const item = { py: 0.5, minHeight: 30, gap: 1 } as const;
	const mono = { fontFamily: "monospace", fontSize: "0.8125rem", flex: 1 } as const;
	const heading = { lineHeight: 1, pt: 1.5, pb: 0.5, fontSize: "0.75rem" } as const;

	return (
		<Box
			sx={{
				display: "grid",
				gridTemplateColumns: { xs: "1fr", md: "280px 1fr" },
				gap: 2,
				alignItems: "start",
			}}
		>
			<Paper
				variant="outlined"
				sx={{
					py: 1,
					position: { md: "sticky" },
					top: { md: 24 },
					maxHeight: { md: "calc(100vh - 48px)" },
					overflowY: "auto",
				}}
			>
				<Box sx={{ px: 1.5, pb: 1 }}>
					<TextField
						size="small"
						fullWidth
						placeholder="Filter"
						value={filter}
						onChange={(event) => setFilter(event.target.value)}
						slotProps={{ htmlInput: { "aria-label": "Filter" } }}
					/>
				</Box>
				<List dense disablePadding>
					{instructions && (
						<ListItemButton
							sx={item}
							selected={isSelected("instructions")}
							onClick={() => setSelected({ kind: "instructions" })}
						>
							Instructions
						</ListItemButton>
					)}
					{tools.length > 0 && (
						<ListSubheader disableSticky sx={heading}>
							Tools
						</ListSubheader>
					)}
					{tools.map((candidate) => (
						<ListItemButton
							key={candidate.name}
							sx={item}
							selected={isSelected("tool", candidate.name)}
							onClick={() => setSelected({ kind: "tool", name: candidate.name })}
						>
							<Box component="span" sx={mono}>
								{candidate.name}
							</Box>
							{writes(candidate) && <WriteChip />}
						</ListItemButton>
					))}
					{prompts.length > 0 && (
						<ListSubheader disableSticky sx={heading}>
							Prompts
						</ListSubheader>
					)}
					{prompts.map((candidate) => (
						<ListItemButton
							key={candidate.name}
							sx={item}
							selected={isSelected("prompt", candidate.name)}
							onClick={() => setSelected({ kind: "prompt", name: candidate.name })}
						>
							<Box component="span" sx={mono}>
								{candidate.name}
							</Box>
						</ListItemButton>
					))}
				</List>
			</Paper>

			<Box sx={{ minWidth: 0 }}>
				{selected?.kind === "instructions" && instructions && (
					<Paper variant="outlined" sx={{ p: 2 }}>
						<Typography variant="h6" component="h2" sx={{ mb: 1.5 }}>
							Instructions
						</Typography>
						<Markdown sx={{ typography: "body2" }}>{instructions}</Markdown>
					</Paper>
				)}
				{view.notice && <AddressNotice notice={view.notice} />}
				{tool && <ToolView key={tool.name} tool={tool} args={args} onArgsChange={setArgs} />}
				{prompt && (
					<PromptView
						key={prompt.name}
						prompt={prompt}
						args={args}
						onArgsChange={setArgs}
					/>
				)}
			</Box>
		</Box>
	);
}

/** What opening the address could not show: a tool or prompt the interface
 * does not offer, or arguments the form cannot hold.
 * spec: MCP#calling-a-tool */
function AddressNotice({ notice }: { notice: AddressRead }) {
	const lines: ReactNode[] = [];
	if (notice.unknown) {
		lines.push(
			<>
				No {notice.unknown.kind} named <code>{notice.unknown.name}</code> is offered.
			</>,
		);
	}
	if (notice.unreadable) lines.push("Left out the arguments, which are not a JSON object.");
	if (notice.dropped.length > 0) {
		lines.push(
			<>
				Left out arguments the form cannot hold:{" "}
				{notice.dropped.map((path, index) => (
					<span key={path}>
						{index > 0 && ", "}
						<code>{path}</code>
					</span>
				))}
			</>,
		);
	}
	return (
		<Alert severity="warning" sx={{ mb: 2 }}>
			{lines.map((line, index) => (
				<Box key={index}>{line}</Box>
			))}
		</Alert>
	);
}

/** A tool or prompt's name, with whether it writes, and its description. */
function Heading({
	name,
	description,
	write,
}: {
	name: string;
	description?: string;
	write?: boolean;
}) {
	return (
		<Box>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
				<Typography variant="h6" component="h2" sx={{ fontFamily: "monospace" }}>
					{name}
				</Typography>
				{write && <WriteChip />}
			</Stack>
			{description && (
				<Markdown sx={{ typography: "body2", color: "text.secondary", "& p": { my: 0.5 } }}>
					{description}
				</Markdown>
			)}
		</Box>
	);
}

type Outcome<T = unknown> =
	| { refused: false; data: T; ms: number }
	| { refused: true; reason: string; returned: unknown; ms: number };

/** A request to the interface made from the page: whether one is in flight,
 * and what the last one came to. A request replaces any still in flight. */
function useRequest<T>() {
	const [pending, setPending] = useState(false);
	const [outcome, setOutcome] = useState<Outcome<T> | null>(null);
	const inFlight = useRef<AbortController | null>(null);
	useEffect(() => () => inFlight.current?.abort(), []);

	const run = async (send: (signal: AbortSignal) => Promise<T>) => {
		inFlight.current?.abort();
		const controller = new AbortController();
		inFlight.current = controller;
		setPending(true);
		const started = performance.now();
		try {
			const data = await send(controller.signal);
			setOutcome({ refused: false, data, ms: performance.now() - started });
		} catch (error) {
			if (controller.signal.aborted) return;
			setOutcome({
				refused: true,
				reason: error instanceof Error ? error.message : String(error),
				returned: error instanceof McpRefusal ? error.returned : undefined,
				ms: performance.now() - started,
			});
		} finally {
			if (inFlight.current === controller) setPending(false);
		}
	};
	return { pending, outcome, run };
}

const KIND_LABELS: Record<RecordKind, string> = {
	application: "application",
	machine: "machine",
	group: "group",
	incident: "incident",
	cluster: "Kubernetes cluster",
};

const linkOf: LinkOf = (path, value) => {
	const link = recordLink(path, value);
	return link ? { to: link.to, title: `Open ${KIND_LABELS[link.kind]}` } : null;
};

function duration(ms: number): string {
	return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`;
}

function asJson(value: unknown): string {
	return typeof value === "string" ? value : JSON.stringify(value, null, 2);
}

/** A tool: its form, the arguments it makes, the call, and what came back.
 * spec: MCP#calling-a-tool */
function ToolView({
	tool,
	args,
	onArgsChange,
}: {
	tool: McpTool;
	args: Record<string, unknown>;
	onArgsChange: (args: Record<string, unknown>) => void;
}) {
	const { can } = usePermissionsStatus();
	const { pending, outcome, run } = useRequest<unknown>();

	// A tool that lists no needs is refused whoever calls it, so it is offered
	// to nobody.
	const needs = needsOf(tool);
	const permitted = needs !== null && needs.every((need) => can(need.noun, need.verb));
	const missing = useMemo(() => missingRequired(tool.inputSchema, args), [tool, args]);
	const argsText = JSON.stringify(args, null, 2);
	const call = () =>
		run(async (signal) => resultData(await callTool(tool.name, args, signal)));

	return (
		<Stack spacing={2}>
			<Paper variant="outlined" sx={{ p: 2 }}>
				<Stack spacing={2}>
					<Heading name={tool.name} description={tool.description} write={writes(tool)} />
					<SchemaForm schema={tool.inputSchema} value={args} onChange={onArgsChange} />
					<Box component="details">
						<Typography
							component="summary"
							variant="body2"
							color="text.secondary"
							sx={{ cursor: "pointer" }}
						>
							Arguments
						</Typography>
						<Box sx={{ position: "relative", mt: 1 }}>
							<Box
								component="pre"
								sx={{
									m: 0,
									p: 1.5,
									pr: 5,
									bgcolor: "action.hover",
									borderRadius: 1,
									fontFamily: "monospace",
									fontSize: "0.8125rem",
									lineHeight: 1.5,
									overflowX: "auto",
								}}
							>
								{argsText}
							</Box>
							<Box sx={{ position: "absolute", top: 4, right: 4 }}>
								<CopyButton text={argsText} label="Copy arguments" />
							</Box>
						</Box>
					</Box>
					{permitted && (
						<Box>
							<GradedAction
								grade={writes(tool) ? "write" : "read-only"}
								action={`Call ${tool.name}`}
							>
								<Button
									variant="contained"
									onClick={call}
									disabled={pending || missing.length > 0}
								>
									{pending ? "Calling…" : "Call"}
								</Button>
							</GradedAction>
						</Box>
					)}
				</Stack>
			</Paper>
			{outcome && <OutcomeView outcome={outcome} />}
		</Stack>
	);
}

/** What a call returned, or why it was refused and what came with that. */
function OutcomeView({ outcome }: { outcome: Outcome }) {
	const shown = outcome.refused ? outcome.returned : outcome.data;
	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center", mb: 1 }}>
				<Typography variant="subtitle2">{outcome.refused ? "Refused" : "Result"}</Typography>
				<Box sx={{ flex: 1 }} />
				<Typography variant="caption" color="text.secondary">
					{duration(outcome.ms)}
				</Typography>
				{shown !== undefined && (
					<CopyButton
						text={asJson(shown)}
						label={outcome.refused ? "Copy what it returned" : "Copy result"}
					/>
				)}
			</Stack>
			<Stack spacing={1.5}>
				{outcome.refused && (
					<Alert severity="error" sx={{ whiteSpace: "pre-wrap" }}>
						{outcome.reason}
					</Alert>
				)}
				{typeof shown === "string" ? (
					<Box
						component="pre"
						sx={{
							m: 0,
							p: 1.5,
							bgcolor: "action.hover",
							borderRadius: 1,
							fontFamily: "monospace",
							fontSize: "0.8125rem",
							whiteSpace: "pre-wrap",
						}}
					>
						{shown}
					</Box>
				) : (
					shown !== undefined && <JsonView value={shown} linkOf={linkOf} />
				)}
			</Stack>
		</Paper>
	);
}

/** A prompt: its description, a form from its arguments, and the messages it
 * renders to.
 * spec: MCP#rendering-a-prompt */
function PromptView({
	prompt,
	args,
	onArgsChange,
}: {
	prompt: McpPrompt;
	args: Record<string, unknown>;
	onArgsChange: (args: Record<string, unknown>) => void;
}) {
	const { pending, outcome, run } = useRequest<McpPromptResult>();
	const schema = useMemo(() => promptSchema(prompt), [prompt]);
	const missing = useMemo(() => missingRequired(schema, args), [schema, args]);
	const render = () =>
		run((signal) =>
			getPrompt(
				prompt.name,
				Object.fromEntries(
					Object.entries(args).filter(
						(entry): entry is [string, string] => typeof entry[1] === "string",
					),
				),
				signal,
			),
		);

	return (
		<Stack spacing={2}>
			<Paper variant="outlined" sx={{ p: 2 }}>
				<Stack spacing={2}>
					<Heading name={prompt.name} description={prompt.description} />
					<SchemaForm schema={schema} value={args} onChange={onArgsChange} />
					<Box>
						<GradedAction grade="read-only" action={`Render ${prompt.name}`}>
							<Button
								variant="contained"
								onClick={render}
								disabled={pending || missing.length > 0}
							>
								{pending ? "Rendering…" : "Render"}
							</Button>
						</GradedAction>
					</Box>
				</Stack>
			</Paper>
			{outcome &&
				(outcome.refused ? (
					<OutcomeView outcome={outcome} />
				) : (
					<MessagesView result={outcome.data} ms={outcome.ms} />
				))}
		</Stack>
	);
}

/** The messages a prompt rendered to, each with its role. */
function MessagesView({ result, ms }: { result: McpPromptResult; ms: number }) {
	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center", mb: 1 }}>
				<Typography variant="subtitle2">Messages</Typography>
				<Box sx={{ flex: 1 }} />
				<Typography variant="caption" color="text.secondary">
					{duration(ms)}
				</Typography>
			</Stack>
			<Stack spacing={1.5}>
				{result.messages.map((message, index) => (
					<Box key={index}>
						<Typography variant="caption" color="text.secondary" component="div">
							{message.role}
						</Typography>
						{message.content.type === "text" ? (
							<Box
								component="pre"
								sx={{
									m: 0,
									p: 1.5,
									bgcolor: "action.hover",
									borderRadius: 1,
									fontFamily: "monospace",
									fontSize: "0.8125rem",
									whiteSpace: "pre-wrap",
								}}
							>
								{message.content.text ?? ""}
							</Box>
						) : (
							<JsonView value={message.content} linkOf={linkOf} />
						)}
					</Box>
				))}
			</Stack>
		</Paper>
	);
}
