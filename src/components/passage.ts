/** Passage text from a PDF or Word file: plain text with fenced code and Markdown table grids. */
export type Segment =
	| { kind: "text"; text: string }
	| { kind: "code"; lang: string; text: string }
	| { kind: "table"; rows: string[][] };

const FENCE = /^```(\S*)\s*$/;
const ROW = /^\|.*\|\s*$/;
const SEPARATOR = /^\|[\s:|-]*-[\s:|-]*\|\s*$/;

function cells(line: string): string[] {
	return line
		.replace(/\\\|/g, "\uE000")
		.trim()
		.slice(1, -1)
		.split("|")
		.map((c) => c.replace(/\uE000/g, "|").trim());
}

/** Splits a passage into text, code and table segments. Never throws on odd input. */
export function splitPassage(text: string): Segment[] {
	const lines = text.split("\n");
	const out: Segment[] = [];
	let buf: string[] = [];
	const flush = () => {
		const t = buf.join("\n").trim();
		if (t) out.push({ kind: "text", text: t });
		buf = [];
	};
	for (let i = 0; i < lines.length; i++) {
		const fence = FENCE.exec(lines[i]);
		if (fence) {
			flush();
			const code: string[] = [];
			for (i++; i < lines.length && !/^```\s*$/.test(lines[i]); i++) {
				code.push(lines[i]);
			}
			const body = code.join("\n").replace(/\s+$/, "");
			if (body.trim()) out.push({ kind: "code", lang: fence[1], text: body });
			continue;
		}
		if (ROW.test(lines[i]) && SEPARATOR.test(lines[i + 1] ?? "")) {
			flush();
			const rows = [cells(lines[i])];
			for (i += 2; i < lines.length && ROW.test(lines[i]); i++) {
				rows.push(cells(lines[i]));
			}
			i--;
			out.push({ kind: "table", rows });
			continue;
		}
		buf.push(lines[i]);
	}
	flush();
	return out;
}

/** One flowing text for places that clamp lines: no fences, tables as "a · b" rows. */
export function flatPassage(text: string): string {
	return splitPassage(text)
		.map((s) =>
			s.kind === "table"
				? s.rows.map((r) => r.filter(Boolean).join(" · ")).join("\n")
				: s.text,
		)
		.join("\n");
}
