import { expect, test } from "bun:test";
import { flatPassage, splitPassage } from "../src/components/passage";

test("plain text stays one segment with its line breaks", () => {
	expect(splitPassage("one\ntwo")).toEqual([
		{ kind: "text", text: "one\ntwo" },
	]);
});

test("fenced code keeps its indentation and language", () => {
	const segs = splitPassage(
		"Fit:\n```r\nf <- function(x) {\n  x\n}\n```\nDone.",
	);
	expect(segs).toEqual([
		{ kind: "text", text: "Fit:" },
		{ kind: "code", lang: "r", text: "f <- function(x) {\n  x\n}" },
		{ kind: "text", text: "Done." },
	]);
});

test("a code fence that was cut off by the passage end still renders as code", () => {
	expect(splitPassage("```\nx <- 1")).toEqual([
		{ kind: "code", lang: "", text: "x <- 1" },
	]);
});

test("a table grid becomes rows, with escaped pipes kept", () => {
	const t = "| A | B |\n| --- | --- |\n| 1 | a\\|b |\nFooter note";
	expect(splitPassage(t)).toEqual([
		{
			kind: "table",
			rows: [
				["A", "B"],
				["1", "a|b"],
			],
		},
		{ kind: "text", text: "Footer note" },
	]);
});

test("flat text drops fences and shows tables as rows", () => {
	const t = "Intro\n```r\nx <- 1\n```\n| A | B |\n| --- | --- |\n| 1 | 2 |";
	expect(flatPassage(t)).toBe("Intro\nx <- 1\nA · B\n1 · 2");
});
