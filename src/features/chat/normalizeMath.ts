/**
 * Cleans up math delimiters in a model reply before Markdown sees it.
 * - `\(..\)` and `\[..\]` become `$..$` and `$$..$$`.
 * - A `$` that is not math (R's `df$col`, "$5 and $10") is escaped.
 * Code (fenced blocks and inline spans) is left alone. Unclosed delimiters are left alone too,
 * so text that is still streaming in is never mangled.
 */
export function normalizeMath(src: string): string {
	if (!src.includes("$") && !src.includes("\\")) return src;
	const out: string[] = [];
	let chunk: string[] = [];
	let fence: string | null = null;
	const flush = () => {
		if (chunk.length) out.push(fixProse(chunk.join("")));
		chunk = [];
	};
	// Keep the line endings so the text round-trips exactly.
	for (const line of src.split(/(?<=\n)/)) {
		const open = /^ {0,3}(`{3,}|~{3,})/.exec(line);
		if (fence === null) {
			if (open) {
				flush();
				fence = open[1];
				out.push(line);
			} else chunk.push(line);
		} else {
			out.push(line);
			const close = /^ {0,3}(`{3,}|~{3,})\s*$/.exec(line);
			if (
				close &&
				close[1][0] === fence[0] &&
				close[1].length >= fence.length
			) {
				fence = null;
			}
		}
	}
	flush();
	return out.join("");
}

/** Prose with inline code spans cut out. */
function fixProse(text: string): string {
	return text
		.split(/(`[^`\n]*`)/)
		.map((part, i) => (i % 2 === 1 ? part : fixMath(part)))
		.join("");
}

function fixMath(text: string): string {
	const tex = text
		.replace(/\\\[([\s\S]+?)\\\]/g, (_, m: string) => `$$${m}$$`)
		.replace(/\\\(([\s\S]+?)\\\)/g, (_, m: string) => `$${m}$`);
	return escapeStrayDollars(tex);
}

const TEX_MARK = /[\\^_{}=]/;
const WORD = /[A-Za-z0-9]/;
const PLAIN_NUMBER =
	/^[\d.,\s\u2013\u2014\u2212-]*\d[\d.,\s\u2013\u2014\u2212-]*(\\?%)?$/;

function escapeStrayDollars(s: string): string {
	let out = "";
	let i = 0;
	while (i < s.length) {
		const c = s[i];
		if (c === "\\" && i + 1 < s.length) {
			out += c + s[i + 1];
			i += 2;
			continue;
		}
		if (c !== "$") {
			out += c;
			i++;
			continue;
		}
		if (s[i + 1] === "$") {
			const end = s.indexOf("$$", i + 2);
			if (end < 0) {
				out += s.slice(i);
				break;
			}
			out += s.slice(i, end + 2);
			i = end + 2;
			continue;
		}
		const afterWord = i > 0 && WORD.test(s[i - 1]);
		const end = nextDollar(s, i + 1);
		if (end < 0) {
			// "df$col" at the end of the text is not the start of a formula.
			out += afterWord ? "\\$" : "$";
			i++;
			continue;
		}
		const inner = s.slice(i + 1, end);
		// After a letter or digit only real TeX counts: "m$^{-2}$" is math, "df$a and df$b" is not.
		if (isCurrency(inner) || (afterWord && !TEX_MARK.test(inner))) {
			out += "\\$";
			i++;
			continue;
		}
		// A bare number or range ("$1986–2022$", "$8\\%$") reads better as plain text.
		if (PLAIN_NUMBER.test(inner)) {
			out += inner.replace("\\%", "%");
			i = end + 1;
			continue;
		}
		out += s.slice(i, end + 1);
		i = end + 1;
	}
	return out;
}

/** Index of the next unescaped single `$`, or -1. */
function nextDollar(s: string, from: number): number {
	for (let j = from; j < s.length; j++) {
		if (s[j] === "\\") j++;
		else if (s[j] === "$") return j;
	}
	return -1;
}

/** True when the text between two `$` reads as prose or money, not as a formula. */
function isCurrency(inner: string): boolean {
	if (inner.length === 0 || /^\s/.test(inner) || /\s$/.test(inner)) return true;
	if (inner.includes("\n\n")) return true;
	if (TEX_MARK.test(inner)) return false;
	return (
		/^\d/.test(inner) &&
		(/[^A-Za-z0-9]$/.test(inner) || /[A-Za-z]{3}/.test(inner))
	);
}
