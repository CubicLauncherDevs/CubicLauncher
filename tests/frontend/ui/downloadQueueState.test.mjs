import { expect, test } from "bun:test";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { pathToFileURL } from "node:url";

async function fixture() {
	const root = resolve(import.meta.dir, "../../..");
	const state = resolve(root, "src/lib/state/downloadQueueState.svelte.ts");
	const stub = `
export const hooks={
	queue:async()=>[],
	getQueue:0,
	unsubs:0,
	listeners:new Map()
};
export const getDownloadQueue=()=>{
	hooks.getQueue++;
	return hooks.queue();
};
export const onAppEvent=(type,handler)=>{
	let handlers=hooks.listeners.get(type);
	if(!handlers){handlers=new Set();hooks.listeners.set(type,handlers);}
	handlers.add(handler);
	return ()=>{
		handlers.delete(handler);
		if(handlers.size===0) hooks.listeners.delete(type);
		hooks.unsubs++;
	};
};
export const emit=(type,data)=>{
	for(const handler of hooks.listeners.get(type)??[]) handler({type,data});
};
export const t=key=>key;
export const launcherStore={loadedInstances:[]};
`;
	const bundle = await Bun.build({
		entrypoints: ["queue-entry"],
		target: "bun",
		conditions: ["browser"],
		plugins: [
			{
				name: "download-queue-fixture",
				setup(build) {
					build.onResolve(
						{ filter: /^(queue-entry|queue-stub)$/ },
						({ path }) => ({ path, namespace: "fixture" }),
					);
					build.onResolve(
						{
							filter: /^(#lib\/api\/cubicApi\.js|#lib\/api\/launcherService\.js|#lib\/i18n\/index\.js|#lib\/state\/state\.svelte\.js)$/,
						},
						() => ({ path: "queue-stub", namespace: "fixture" }),
					);
					build.onLoad(
						{ filter: /.*/, namespace: "fixture" },
						({ path }) => ({
							loader: "js",
							resolveDir: root,
							contents:
								path === "queue-stub"
									? stub
									: `
export {initDownloadQueueState,destroyDownloadQueueState,downloads,isVersionDownloading} from ${JSON.stringify(state)};
export * from 'queue-stub';`,
						}),
					);
				},
			},
		],
	});
	expect(bundle.success, bundle.logs.join("\n")).toBe(true);
	const directory = await mkdtemp(join(tmpdir(), "download-queue-"));
	try {
		const entry = join(directory, "fixture.mjs");
		await writeFile(entry, await bundle.outputs[0].text());
		return {
			...(await import(pathToFileURL(entry).href)),
			cleanup: () => rm(directory, { recursive: true, force: true }),
		};
	} catch (error) {
		await rm(directory, { recursive: true, force: true });
		throw error;
	}
}

test("hydrates one queue snapshot with active, done and error states", async () => {
	const f = await fixture();
	f.hooks.queue = async () => [
		{ version: "active", status: "downloading", current: 1, total: 2 },
		{ version: "done", status: "done", current: 1, total: 1 },
		{
			version: "failed",
			status: { error: "network" },
			current: 0,
			total: 1,
		},
	];
	try {
		f.initDownloadQueueState();
		f.initDownloadQueueState();
		await Bun.sleep(0);
		expect(f.hooks.getQueue).toBe(1);
		expect(f.downloads.size).toBe(3);
		expect(f.isVersionDownloading("active")).toBe(true);
		expect(f.isVersionDownloading("done")).toBe(false);
		expect(f.isVersionDownloading("failed")).toBe(false);
		expect(f.downloads.get("failed").error).toBe("network");
	} finally {
		f.destroyDownloadQueueState();
		await f.cleanup();
	}
});

test("uses the shared subscription for download events and releases it on destroy", async () => {
	const f = await fixture();
	try {
		f.initDownloadQueueState();
		await Bun.sleep(0);
		f.emit("DEnqueue", { version: "queued" });
		expect(f.isVersionDownloading("queued")).toBe(true);
		f.emit("DProgress", {
			version: "queued",
			stage: "library",
			item_current: 1,
			item_total: 2,
			bytes_current: 1,
			bytes_total: 2,
		});
		f.emit("DProgress", {
			version: "queued",
			stage: "library",
			item_current: 2,
			item_total: 2,
			bytes_current: 2,
			bytes_total: 2,
		});
		await Bun.sleep(30);
		expect(f.downloads.get("queued").activeType).toBe("Library");
		expect(f.downloads.get("queued").segs.Library).toEqual({
			current: 2,
			total: 2,
		});
		f.emit("DFinish", { version: "queued" });
		expect(f.isVersionDownloading("queued")).toBe(false);
		f.emit("DError", { version: "broken", message: "disk full" });
		expect(f.isVersionDownloading("broken")).toBe(false);
		expect(f.downloads.get("broken").error).toBe("disk full");
		expect(f.hooks.unsubs).toBe(0);
	} finally {
		f.destroyDownloadQueueState();
		expect(f.hooks.unsubs).toBe(5);
		expect(f.downloads.size).toBe(0);
		await f.cleanup();
	}
});

test("pending progress is flushed before a terminal event", async () => {
	const f = await fixture();
	try {
		f.initDownloadQueueState();
		await Bun.sleep(0);
		f.emit("DEnqueue", { version: "queued" });
		f.emit("DProgress", {
			version: "queued",
			stage: "asset",
			item_current: 3,
			item_total: 4,
			bytes_current: 0,
			bytes_total: 0,
		});
		f.emit("DFinish", { version: "queued" });
		expect(f.downloads.get("queued").done).toBe(true);
		expect(f.downloads.get("queued").activeType).toBe(null);
		expect(f.downloads.get("queued").segs.Asset).toEqual({
			current: 3,
			total: 4,
		});
	} finally {
		f.destroyDownloadQueueState();
		await f.cleanup();
	}
});

test("a late queue response cannot repopulate a destroyed state", async () => {
	const f = await fixture();
	let release;
	f.hooks.queue = () =>
		new Promise((resolve) => {
			release = resolve;
		});
	try {
		f.initDownloadQueueState();
		f.destroyDownloadQueueState();
		release([
			{ version: "late", status: "downloading", current: 0, total: 1 },
		]);
		await Bun.sleep(0);
		expect(f.downloads.size).toBe(0);
	} finally {
		f.destroyDownloadQueueState();
		await f.cleanup();
	}
});
