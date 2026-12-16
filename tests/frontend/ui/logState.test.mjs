import { expect, test } from "bun:test";
import { resolve } from "node:path";
import { svelteModules } from "../fixtures/svelteModules.ts";

async function fixture() {
	const root = resolve(import.meta.dir, "../../..");
	const state = resolve(root, "src/lib/components/log/logState.svelte.ts");
	const bundle = await Bun.build({
		entrypoints: ["log-state-entry"],
		target: "bun",
		plugins: [
			await svelteModules(),
			{
				name: "log-state-fixture",
				setup(build) {
					build.onResolve({ filter: /^log-state-entry$/ }, () => ({
						path: "log-state-entry",
						namespace: "fixture",
					}));
					build.onLoad({ filter: /.*/, namespace: "fixture" }, () => ({
						loader: "js",
						resolveDir: root,
						contents: `export { LogState } from ${JSON.stringify(state)};`,
					}));
				},
			},
		],
	});
	expect(bundle.success, bundle.logs.join("\n")).toBe(true);
	return import(
		`data:text/javascript;base64,${Buffer.from(await bundle.outputs[0].text()).toString("base64")}`
	);
}

const raw = (id) => ({
	id,
	line: `line ${id}`,
	stream: "stdout",
	level: "info",
	timestamp: id,
});

function rendererStub() {
	return {
		removed: [],
		appended: [],
		rebuilds: 0,
		visibilityUpdates: 0,
		removeLines(lines) {
			this.removed.push(...lines.map((line) => line.id));
		},
		appendLines(lines) {
			this.appended.push(...lines.map((line) => line.id));
		},
		rebuild() {
			this.rebuilds++;
		},
		applyLevelVisibility() {
			this.visibilityUpdates++;
		},
		clear() {},
		detach() {},
	};
}

test("trims old lines incrementally instead of rebuilding the whole view", async () => {
	const { LogState } = await fixture();
	const renderer = rendererStub();
	const log = new LogState();
	log.maxLines = 3;
	log.setRenderer(renderer);
	log.ingestHistory([raw(1), raw(2)]);
	log.ingestBatch([raw(3), raw(4)]);

	expect(renderer.rebuilds).toBe(0);
	expect(renderer.removed).toEqual([1]);
	expect(renderer.appended).toEqual([3, 4]);
	expect(log.lines.map((line) => line.id)).toEqual([2, 3, 4]);
});

test("drops the overflowing prefix of a batch larger than the history limit", async () => {
	const { LogState } = await fixture();
	const renderer = rendererStub();
	const log = new LogState();
	log.maxLines = 3;
	log.setRenderer(renderer);
	log.ingestHistory([raw(10), raw(11)]);
	log.ingestBatch([raw(12), raw(13), raw(14), raw(15)]);

	expect(renderer.removed).toEqual([10, 11, 12]);
	expect(renderer.appended).toEqual([13, 14, 15]);
	expect(log.lines.map((line) => line.id)).toEqual([13, 14, 15]);
});

test("level changes rebuild with the active levels and privacy stays effective", async () => {
	const { LogState } = await fixture();
	const renderer = rendererStub();
	const log = new LogState();
	log.setRenderer(renderer);
	log.ingestHistory([raw(1), raw(2)]);
	log.setLevels(["warn"]);
	expect(renderer.rebuilds).toBe(1);
	expect(log.lineVisible(log.lines[0])).toBe(false);

	log.setLevels(["info"]);
	expect(renderer.rebuilds).toBe(2);
	expect(log.lineVisible(log.lines[0])).toBe(true);

	log.setPrivacyTerms(["line 2"]);
	expect(log.lineVisible(log.lines[0])).toBe(true);
	expect(log.lineVisible(log.lines[1])).toBe(false);

	log.searchInput("line");
	log.flushSearch();
	expect(renderer.rebuilds).toBe(3);
});
