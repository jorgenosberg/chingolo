import { expect, test } from "bun:test";
import { normalizeMath } from "../src/features/chat/normalizeMath";

test("inline and display math pass through", () => {
	expect(normalizeMath("Energy is $E = mc^2$ here.")).toBe(
		"Energy is $E = mc^2$ here.",
	);
	expect(normalizeMath("$$\\frac{a}{b}$$")).toBe("$$\\frac{a}{b}$$");
});

test("\\( \\) and \\[ \\] become dollar delimiters", () => {
	expect(normalizeMath("so \\(x^2\\) and")).toBe("so $x^2$ and");
	expect(normalizeMath("\\[\nx = 1\n\\]")).toBe("$$\nx = 1\n$$");
});

test("percent in math is kept, plain money is escaped", () => {
	expect(normalizeMath("only $8\\%$ left")).toBe("only 8% left");
	expect(normalizeMath("between $5 and $10 a month")).toBe(
		"between \\$5 and $10 a month",
	);
	expect(normalizeMath("$5, $10 and $20")).toBe("\\$5, \\$10 and $20");
	expect(normalizeMath("$5-$10")).toBe("\\$5-$10");
});

test("plain numbers and ranges lose their dollars, real formulas keep them", () => {
	expect(normalizeMath("in $1986–2022$ and $17–20$ lakes")).toBe(
		"in 1986–2022 and 17–20 lakes",
	);
	expect(normalizeMath("dropped by 258 mmol m$^{-2}$ (about $0.63$)")).toBe(
		"dropped by 258 mmol m$^{-2}$ (about 0.63)",
	);
	expect(normalizeMath("$1.1 \\times 10^7$")).toBe("$1.1 \\times 10^7$");
});

test("R's df$col in prose is escaped, in code it is not", () => {
	expect(normalizeMath("use df$col to read it")).toBe(
		"use df\\$col to read it",
	);
	expect(normalizeMath("use `df$col` here")).toBe("use `df$col` here");
	expect(normalizeMath("df$a and df$b, then df$c")).toBe(
		"df\\$a and df\\$b, then df\\$c",
	);
	const fenced = "```r\nx <- df$a + df$b\n```\nthen $y_1$";
	expect(normalizeMath(fenced)).toBe(fenced);
});

test("unclosed delimiters from a streaming reply are left alone", () => {
	expect(normalizeMath("so far $$x +")).toBe("so far $$x +");
	expect(normalizeMath("so far $x +")).toBe("so far $x +");
	expect(normalizeMath("so far \\(x +")).toBe("so far \\(x +");
	expect(normalizeMath("```r\nx <- 1")).toBe("```r\nx <- 1");
});

test("text with no dollars or backslashes is untouched", () => {
	expect(normalizeMath("plain text")).toBe("plain text");
});
