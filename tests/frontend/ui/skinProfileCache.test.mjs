import { expect, test } from "bun:test";
import {
	loadSkinProfile,
	peekSkinProfile,
} from "../../../src/lib/utils/skinProfileCache.ts";

test("coalesces concurrent loads and reuses the cached profile", async () => {
	let calls = 0;
	const key = "test:coalesce";
	const load = async () => {
		calls++;
		return { id: key };
	};

	const [first, second] = await Promise.all([
		loadSkinProfile(key, load),
		loadSkinProfile(key, load),
	]);

	expect(calls).toBe(1);
	expect(first).toEqual(second);
	expect(peekSkinProfile(key)).toEqual({ id: key });

	await loadSkinProfile(key, load);
	expect(calls).toBe(1);
});

test("a forced load bypasses the cached profile", async () => {
	let calls = 0;
	const key = "test:force";
	const load = async () => ({ call: ++calls });

	await loadSkinProfile(key, load);
	const next = await loadSkinProfile(key, load, true);

	expect(calls).toBe(2);
	expect(next).toEqual({ call: 2 });
});

test("does not cache failed lookups", async () => {
	let calls = 0;
	const key = "test:null";
	const load = async () => {
		calls++;
		return null;
	};

	await loadSkinProfile(key, load);
	await loadSkinProfile(key, load);

	expect(calls).toBe(2);
	expect(peekSkinProfile(key)).toBeUndefined();
});
