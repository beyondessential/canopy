import {
	Box,
	Button,
	Checkbox,
	FormControlLabel,
	FormHelperText,
	IconButton,
	InputAdornment,
	MenuItem,
	Stack,
	TextField,
	Tooltip,
	Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import CloseIcon from "@mui/icons-material/Close";
import { type ReactNode, useEffect, useRef, useState } from "react";
import {
	type Input,
	describe,
	initialItem,
	unwrap,
	variantOf,
} from "../lib/jsonSchema";
import type { JsonSchema } from "../lib/mcp";

/**
 * A form built from a JSON Schema object, producing the object it describes:
 * a fleet query tool's arguments from its input schema. An optional input left
 * empty is left out of the object, except an optional string marked to be sent
 * empty. Lists and objects of further inputs are nested forms.
 * spec: MCP#calling-a-tool
 */
export default function SchemaForm({
	schema,
	value,
	onChange,
}: {
	schema: JsonSchema;
	value: Record<string, unknown>;
	onChange: (value: Record<string, unknown>) => void;
}) {
	const { input } = describe(schema, schema);
	if (input.kind !== "object") return null;
	return (
		<ObjectFields input={input} root={schema} value={value} onChange={onChange} />
	);
}

type ObjectInput = Extract<Input, { kind: "object" }>;

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Whether an input takes a row of its own rather than a column. */
function wide(input: Input): boolean {
	return !["string", "number", "enum"].includes(input.kind);
}

function ObjectFields({
	input,
	root,
	value,
	onChange,
}: {
	input: ObjectInput;
	root: JsonSchema;
	value: Record<string, unknown>;
	onChange: (value: Record<string, unknown>) => void;
}) {
	const set = (name: string, next: unknown) => {
		const updated = { ...value };
		if (next === undefined) delete updated[name];
		else updated[name] = next;
		onChange(updated);
	};
	const fields = input.properties
		.map(([name, schema]) => ({ name, schema, described: describe(schema, root) }))
		.filter(({ described }) => described.input.kind !== "const");
	if (fields.length === 0) return null;
	return (
		<Box
			sx={{
				display: "grid",
				gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" },
				columnGap: 2,
				rowGap: 2.5,
			}}
		>
			{fields.map(({ name, schema, described }) => (
				<Box
					key={name}
					sx={wide(described.input) ? { gridColumn: "1 / -1" } : undefined}
				>
					<SchemaInput
						schema={schema}
						root={root}
						label={name}
						required={input.required.has(name)}
						omittable={!input.required.has(name)}
						value={value[name]}
						onChange={(next) => set(name, next)}
					/>
				</Box>
			))}
		</Box>
	);
}

/** A description as helper text: its paragraphs, with `code` set as code. */
export function HelperText({ text }: { text: string }) {
	return (
		<>
			{unwrap(text).map((paragraph, index) => (
				<Box component="span" key={index} sx={{ display: "block" }}>
					{withCode(paragraph)}
				</Box>
			))}
		</>
	);
}

function withCode(text: string): ReactNode[] {
	return text.split(/`([^`]+)`/).map((part, index) =>
		index % 2 === 1 ? (
			<Box component="code" key={index} sx={{ fontFamily: "monospace" }}>
				{part}
			</Box>
		) : (
			part
		),
	);
}

interface InputProps {
	schema: JsonSchema;
	root: JsonSchema;
	label: string;
	/** Marked as required. */
	required: boolean;
	/** Left out of the object when empty, rather than kept as an empty value. */
	omittable: boolean;
	value: unknown;
	onChange: (value: unknown) => void;
}

function SchemaInput(props: InputProps) {
	const { input, description } = describe(props.schema, props.root);
	const helper = description ? <HelperText text={description} /> : undefined;
	switch (input.kind) {
		case "string":
			return <StringInput {...props} helper={helper} />;
		case "number":
			return <NumberInput {...props} integer={input.integer} helper={helper} />;
		case "boolean":
			return <BooleanInput {...props} helper={helper} />;
		case "enum":
			return <EnumInput {...props} options={input.options} helper={helper} />;
		case "const":
			return null;
		case "object":
			return (
				<Group label={props.label} required={props.required} helper={helper}>
					<ObjectFields
						input={input}
						root={props.root}
						value={isRecord(props.value) ? props.value : {}}
						onChange={(next) =>
							props.onChange(
								props.omittable && Object.keys(next).length === 0 ? undefined : next,
							)
						}
					/>
				</Group>
			);
		case "array":
			return <ListInput {...props} items={input.items} helper={helper} />;
		case "union":
			return <UnionInput {...props} input={input} helper={helper} />;
		case "json":
			return <JsonInput {...props} helper={helper} />;
	}
}

/** What an emptied input becomes: left out where it may be or must be filled
 * in, otherwise the empty value. */
function emptied(props: InputProps, empty: unknown): unknown {
	return props.omittable || props.required ? undefined : empty;
}

/**
 * A text input. One the object may leave out can, while empty, be marked to be
 * sent as an empty string rather than left out, since a tool may read the two
 * differently (a blank link that clears it, an absent one that keeps it).
 */
function StringInput(props: InputProps & { helper?: ReactNode }) {
	const text = typeof props.value === "string" ? props.value : "";
	const sentEmpty = props.value === "";
	const toggle = props.omittable && text === "" && (
		<InputAdornment position="end">
			<Tooltip title={sentEmpty ? "Leave out" : "Send empty"}>
				<IconButton
					size="small"
					aria-label={`Send ${props.label} empty`}
					aria-pressed={sentEmpty}
					color={sentEmpty ? "primary" : "default"}
					onClick={() => props.onChange(sentEmpty ? undefined : "")}
					sx={{ fontFamily: "monospace", fontSize: "0.8125rem" }}
				>
					""
				</IconButton>
			</Tooltip>
		</InputAdornment>
	);
	return (
		<TextField
			size="small"
			fullWidth
			multiline
			maxRows={10}
			label={props.label}
			required={props.required}
			value={text}
			onChange={(event) =>
				props.onChange(
					event.target.value === "" ? emptied(props, "") : event.target.value,
				)
			}
			helperText={props.helper}
			slotProps={toggle ? { input: { endAdornment: toggle } } : undefined}
		/>
	);
}

/**
 * Text that stands for a value, kept as typed while it says nothing valid, and
 * replaced when the value is changed from outside.
 */
function useTyped(value: unknown, show: (value: unknown) => string) {
	const [text, setText] = useState(() => show(value));
	const emitted = useRef(value);
	useEffect(() => {
		if (value !== emitted.current) {
			emitted.current = value;
			setText(show(value));
		}
	}, [value, show]);
	return {
		text,
		type: (next: string, parsed: unknown, onChange: (value: unknown) => void) => {
			setText(next);
			emitted.current = parsed;
			onChange(parsed);
		},
	};
}

const showNumber = (value: unknown) => (typeof value === "number" ? String(value) : "");

function NumberInput(props: InputProps & { integer: boolean; helper?: ReactNode }) {
	const { text, type } = useTyped(props.value, showNumber);
	const parsed = Number(text);
	const invalid =
		text.trim() !== "" &&
		(!Number.isFinite(parsed) || (props.integer && !Number.isInteger(parsed)));
	return (
		<TextField
			size="small"
			fullWidth
			type="number"
			label={props.label}
			required={props.required}
			value={text}
			error={invalid}
			slotProps={{ htmlInput: { step: props.integer ? 1 : "any" } }}
			onChange={(event) => {
				const next = event.target.value;
				const number = Number(next);
				const valid =
					Number.isFinite(number) && (!props.integer || Number.isInteger(number));
				type(
					next,
					next.trim() === "" ? emptied(props, null) : valid ? number : emptied(props, null),
					props.onChange,
				);
			}}
			helperText={
				invalid ? (props.integer ? "Not a whole number" : "Not a number") : props.helper
			}
		/>
	);
}

/**
 * A checkbox. One the object may leave out has a third state, shown as
 * indeterminate, for leaving it out; activating it goes from left out to true
 * to false and back.
 */
function BooleanInput(props: InputProps & { helper?: ReactNode }) {
	const value = props.value;
	const next = () => {
		if (!props.omittable) return value !== true;
		return value === undefined ? true : value === true ? false : undefined;
	};
	return (
		<Box>
			<FormControlLabel
				label={props.label}
				required={props.required}
				control={
					<Checkbox
						size="small"
						checked={value === true}
						indeterminate={props.omittable && value === undefined}
						onChange={() => props.onChange(next())}
					/>
				}
			/>
			{props.helper && <FormHelperText sx={{ mt: 0, mx: "14px" }}>{props.helper}</FormHelperText>}
		</Box>
	);
}

function EnumInput(
	props: InputProps & {
		options: readonly (string | number | boolean)[];
		helper?: ReactNode;
	},
) {
	const index = props.options.findIndex((option) => option === props.value);
	return (
		<TextField
			select
			size="small"
			fullWidth
			label={props.label}
			required={props.required}
			value={index >= 0 ? String(index) : ""}
			onChange={(event) =>
				props.onChange(
					event.target.value === ""
						? emptied(props, null)
						: props.options[Number(event.target.value)],
				)
			}
			helperText={props.helper}
		>
			{props.omittable && (
				<MenuItem value="">
					<em>None</em>
				</MenuItem>
			)}
			{props.options.map((option, i) => (
				<MenuItem key={String(option)} value={String(i)}>
					{String(option)}
				</MenuItem>
			))}
		</TextField>
	);
}

/** A labelled frame around nested inputs. */
function Group({
	label,
	required,
	helper,
	children,
	action,
}: {
	label: string;
	required: boolean;
	helper?: ReactNode;
	children: ReactNode;
	action?: ReactNode;
}) {
	return (
		<Box
			component="fieldset"
			sx={{ m: 0, border: 1, borderColor: "divider", borderRadius: 1, px: 2, pt: 1, pb: 2 }}
		>
			<Typography
				component="legend"
				variant="caption"
				color="text.secondary"
				sx={{ px: 0.5 }}
			>
				{label}
				{required && " *"}
			</Typography>
			{helper && <FormHelperText sx={{ mt: 0, mb: 1.5 }}>{helper}</FormHelperText>}
			<Stack spacing={2}>{children}</Stack>
			{action}
		</Box>
	);
}

function ListInput(props: InputProps & { items: JsonSchema; helper?: ReactNode }) {
	const list = Array.isArray(props.value) ? props.value : [];
	const itemInput = describe(props.items, props.root).input;
	const update = (next: unknown[]) =>
		props.onChange(next.length === 0 && props.omittable ? undefined : next);
	return (
		<Group
			label={props.label}
			required={props.required}
			helper={props.helper}
			action={
				<Button
					size="small"
					startIcon={<AddIcon />}
					sx={{ mt: list.length > 0 ? 1.5 : 0 }}
					aria-label={`Add to ${props.label}`}
					onClick={() => update([...list, initialItem(props.items, props.root)])}
				>
					Add
				</Button>
			}
		>
			{list.map((item, index) => {
				const label = `${props.label}[${index}]`;
				const remove = (
					<IconButton
						size="small"
						aria-label={`Remove ${label}`}
						onClick={() => update(list.filter((_, i) => i !== index))}
					>
						<CloseIcon fontSize="small" />
					</IconButton>
				);
				const change = (next: unknown) =>
					update(list.map((old, i) => (i === index ? (next ?? null) : old)));
				return itemInput.kind === "object" ? (
					<Group key={index} label={label} required={false}>
						<Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
							<Box sx={{ flex: 1 }}>
								<ObjectFields
									input={itemInput}
									root={props.root}
									value={isRecord(item) ? item : {}}
									onChange={change}
								/>
							</Box>
							{remove}
						</Box>
					</Group>
				) : (
					<Box key={index} sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
						<Box sx={{ flex: 1 }}>
							<SchemaInput
								schema={props.items}
								root={props.root}
								label={label}
								required={false}
								omittable={false}
								value={item}
								onChange={change}
							/>
						</Box>
						{remove}
					</Box>
				);
			})}
		</Group>
	);
}

function UnionInput(
	props: InputProps & {
		input: Extract<Input, { kind: "union" }>;
		helper?: ReactNode;
	},
) {
	const { variants } = props.input;
	const [chosen, setChosen] = useState(-1);
	const fromValue = variantOf(props.value, variants, props.root);
	const index = fromValue >= 0 ? fromValue : props.value === undefined ? -1 : chosen;
	const variant = index >= 0 ? variants[index] : undefined;
	const variantInput = variant ? describe(variant.schema, props.root).input : undefined;

	return (
		<Stack spacing={2}>
			<TextField
				select
				size="small"
				fullWidth
				label={props.label}
				required={props.required}
				value={index >= 0 ? String(index) : ""}
				onChange={(event) => {
					const next = event.target.value === "" ? -1 : Number(event.target.value);
					setChosen(next);
					props.onChange(
						next < 0
							? emptied(props, null)
							: initialItem(variants[next].schema, props.root),
					);
				}}
				helperText={props.helper}
			>
				{props.omittable && (
					<MenuItem value="">
						<em>None</em>
					</MenuItem>
				)}
				{variants.map((option, i) => (
					<MenuItem key={i} value={String(i)}>
						{option.label}
					</MenuItem>
				))}
			</TextField>
			{variant && variantInput?.kind === "object" && (
				<Group label={variant.label} required={false}>
					<ObjectFields
						input={variantInput}
						root={props.root}
						value={isRecord(props.value) ? props.value : {}}
						onChange={props.onChange}
					/>
				</Group>
			)}
			{variant && variantInput && variantInput.kind !== "object" && (
				<SchemaInput
					schema={variant.schema}
					root={props.root}
					label={variant.label}
					required={false}
					omittable={false}
					value={props.value}
					onChange={props.onChange}
				/>
			)}
		</Stack>
	);
}

const showJson = (value: unknown) =>
	value === undefined ? "" : JSON.stringify(value, null, 2);

/** Input the form has no better control for, entered as JSON. */
function JsonInput(props: InputProps & { helper?: ReactNode }) {
	const { text, type } = useTyped(props.value, showJson);
	let invalid = false;
	if (text.trim() !== "") {
		try {
			JSON.parse(text);
		} catch {
			invalid = true;
		}
	}
	return (
		<TextField
			size="small"
			fullWidth
			multiline
			minRows={2}
			maxRows={12}
			label={props.label}
			required={props.required}
			value={text}
			error={invalid}
			slotProps={{ htmlInput: { sx: { fontFamily: "monospace" } } }}
			onChange={(event) => {
				const next = event.target.value;
				let parsed: unknown = emptied(props, null);
				if (next.trim() !== "") {
					try {
						parsed = JSON.parse(next);
					} catch {
						parsed = emptied(props, null);
					}
				}
				type(next, parsed, props.onChange);
			}}
			helperText={invalid ? "Not JSON" : props.helper}
		/>
	);
}
