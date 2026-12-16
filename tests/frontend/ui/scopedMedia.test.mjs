import { expect, test } from "bun:test";
import { createScopedMedia } from "../../../src/lib/state/scopedMedia.ts";

async function waitFor(condition) {
	for (let i = 0; i < 100 && !condition(); i++) await Bun.sleep(10);
	expect(condition()).toBe(true);
}

function fakeImage() {
	return {
		ok: true,
		async blob() {
			return new Blob(["image"]);
		},
	};
}

test("shares one request and blob URL until the last consumer releases it", async () => {
	const requests = [];
	const revoked = [];
	let created = 0;
	const media = createScopedMedia({
		fetcher: async (src, init) => {
			requests.push({ src, init });
			return fakeImage();
		},
		createObjectURL: () => `blob:image-${++created}`,
		revokeObjectURL: (url) => revoked.push(url),
	});
	const first = [];
	const second = [];
	const releaseFirst = media.acquire("asset://icon.png", (url) =>
		first.push(url),
	);
	const releaseSecond = media.acquire("asset://icon.png", (url) =>
		second.push(url),
	);
	await waitFor(() => first.length === 1);

	expect(requests).toHaveLength(1);
	expect(requests[0].init.cache).toBe("default");
	expect(requests[0].init.signal).toBeInstanceOf(AbortSignal);
	expect(first).toEqual(["blob:image-1"]);
	expect(second).toEqual(["blob:image-1"]);
	expect(media.activeUrls).toBe(1);

	releaseFirst();
	expect(revoked).toEqual([]);
	expect(media.activeUrls).toBe(1);

	const shared = [];
	const releaseShared = media.acquire("asset://icon.png", (url) =>
		shared.push(url),
	);
	await waitFor(() => shared.length === 1);
	expect(shared).toEqual(["blob:image-1"]);
	releaseSecond();
	expect(revoked).toEqual([]);
	releaseShared();
	expect(revoked).toEqual(["blob:image-1"]);
	expect(media.activeUrls).toBe(0);
});

test("destroy aborts and ignores late image responses", async () => {
	let resolveFetch;
	let created = 0;
	const revoked = [];
	const media = createScopedMedia({
		fetcher: () =>
			new Promise((resolve) => {
				resolveFetch = resolve;
			}),
		createObjectURL: () => `blob:image-${++created}`,
		revokeObjectURL: (url) => revoked.push(url),
	});
	const loaded = [];
	const errors = [];
	media.acquire(
		"asset://late.png",
		(url) => loaded.push(url),
		(error) => errors.push(error),
	);
	media.destroy();
	resolveFetch(fakeImage());
	await Bun.sleep(20);

	expect(created).toBe(0);
	expect(loaded).toEqual([]);
	expect(errors).toEqual([]);
	expect(revoked).toEqual([]);
	expect(media.activeUrls).toBe(0);
});

test("failed requests release their entry and can be retried", async () => {
	let attempts = 0;
	const media = createScopedMedia({
		fetcher: async () => {
			attempts++;
			if (attempts === 1) throw new Error("offline");
			return fakeImage();
		},
		createObjectURL: () => "blob:retry",
		revokeObjectURL: () => {},
	});
	const errors = [];
	media.acquire(
		"asset://retry.png",
		() => {},
		(error) => errors.push(error),
	);
	await waitFor(() => errors.length === 1);
	expect(String(errors[0])).toContain("offline");
	expect(media.activeUrls).toBe(0);

	const loaded = [];
	media.acquire("asset://retry.png", (url) => loaded.push(url));
	await waitFor(() => loaded.length === 1);
	expect(attempts).toBe(2);
	expect(loaded).toEqual(["blob:retry"]);
	media.destroy();
});
