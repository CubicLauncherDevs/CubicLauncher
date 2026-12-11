import { SvelteMap } from "svelte/reactivity";
import type { MarketProject } from "#lib/types/market.js";
import { MAX_CACHED_PAGES } from "#lib/state/market/types.js";

export function createMarketPagination() {
	// API metadata is immutable. Replacing the list avoids a deep proxy/source
	// graph for every cached project and lets evicted pages be collected directly.
	let items = $state.raw<MarketProject[]>([]);
	let total = $state(0);
	let offset = $state(0);
	let hasMore = $state(true);
	let loadedCount = $state(0);
	let failedPageOffset: number | undefined;
	const pages = new SvelteMap<number, MarketProject[]>();
	const visiblePositions = new SvelteMap<string, number>();

	function reset() {
		pages.clear();
		visiblePositions.clear();
		loadedCount = 0;
		failedPageOffset = undefined;
		offset = 0;
		hasMore = true;
		items = [];
		total = 0;
	}

	function clear() {
		pages.clear();
		visiblePositions.clear();
		loadedCount = 0;
		hasMore = false;
		items = [];
		total = 0;
	}

	function append(
		mapped: MarketProject[],
		resultTotal: number,
		pageOffset: number,
	) {
		if (pageOffset >= loadedCount) {
			hasMore =
				mapped.length > 0 && pageOffset + mapped.length < resultTotal;
		}
		loadedCount = Math.min(
			resultTotal,
			Math.max(loadedCount, pageOffset + mapped.length),
		);
		offset = loadedCount;
		total = resultTotal;
		pages.delete(pageOffset);
		pages.set(pageOffset, mapped);
		while (pages.size > MAX_CACHED_PAGES) {
			const oldest = pages.keys().next().value;
			if (oldest === undefined) break;
			pages.delete(oldest);
		}
		// The virtual grid keeps provider offsets even when pages overlap.
		// Null slots are duplicates; absent pages alone need fetching again.
		visiblePositions.clear();
		const retained: MarketProject[] = [];
		for (const [start, page] of pages) {
			for (let i = 0; i < page.length; i++) {
				const item = page[i];
				const previous = visiblePositions.get(item.id);
				visiblePositions.set(
					item.id,
					Math.min(previous ?? Infinity, start + i),
				);
				if (previous === undefined) {
					retained.push(item);
				}
			}
		}
		items = retained;
	}

	function getItem(index: number): MarketProject | null | undefined {
		for (const [start, page] of pages) {
			if (index >= start && index < start + page.length) {
				const item = page[index - start];
				return visiblePositions.get(item.id) === index ? item : null;
			}
		}
		return undefined;
	}

	return {
		get items() {
			return items;
		},
		set items(next: MarketProject[]) {
			items = next;
		},
		get total() {
			return total;
		},
		set total(value: number) {
			total = value;
		},
		get offset() {
			return offset;
		},
		set offset(value: number) {
			offset = value;
		},
		get hasMore() {
			return hasMore;
		},
		set hasMore(value: boolean) {
			hasMore = value;
		},
		get loadedCount() {
			return loadedCount;
		},
		set loadedCount(value: number) {
			loadedCount = value;
		},
		get failedPageOffset() {
			return failedPageOffset;
		},
		set failedPageOffset(value: number | undefined) {
			failedPageOffset = value;
		},
		get pages() {
			return pages;
		},
		get cachedPageCount() {
			return pages.size;
		},
		reset,
		clear,
		append,
		getItem,
	};
}
