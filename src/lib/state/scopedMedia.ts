import { getContext, onDestroy, setContext } from "svelte";

interface Listener {
	onLoad: (url: string) => void;
	onError?: (error: unknown) => void;
}

interface Entry {
	src: string;
	listeners: Set<Listener>;
	controller: AbortController;
	url: string | null;
}

interface ScopedMediaOptions {
	fetcher?: typeof fetch;
	createObjectURL?: (blob: Blob) => string;
	revokeObjectURL?: (url: string) => void;
}

export interface ScopedMedia {
	acquire(
		src: string,
		onLoad: (url: string) => void,
		onError?: (error: unknown) => void,
	): () => void;
	destroy(): void;
	readonly activeUrls: number;
}

export function createScopedMedia(
	options: ScopedMediaOptions = {},
): ScopedMedia {
	const fetcher = options.fetcher ?? ((input, init) => fetch(input, init));
	const createUrl =
		options.createObjectURL ?? ((blob) => URL.createObjectURL(blob));
	const revokeUrl =
		options.revokeObjectURL ?? ((url) => URL.revokeObjectURL(url));
	const entries = new Map<string, Entry>();
	let disposed = false;
	let activeUrls = 0;

	function releaseEntry(entry: Entry) {
		entry.controller.abort();
		if (entry.url) {
			revokeUrl(entry.url);
			entry.url = null;
			activeUrls--;
		}
	}

	async function load(entry: Entry) {
		try {
			const response = await fetcher(entry.src, {
				signal: entry.controller.signal,
				cache: "default",
			});
			if (!response.ok) {
				throw new Error(`Image request failed: ${response.status}`);
			}
			const blob = await response.blob();
			if (
				disposed ||
				entries.get(entry.src) !== entry ||
				entry.listeners.size === 0
			) {
				return;
			}
			const url = createUrl(blob);
			entry.url = url;
			activeUrls++;
			for (const listener of [...entry.listeners]) {
				if (entries.get(entry.src) !== entry) break;
				listener.onLoad(url);
			}
		} catch (error) {
			if (
				disposed ||
				entry.controller.signal.aborted ||
				entries.get(entry.src) !== entry
			) {
				return;
			}
			entries.delete(entry.src);
			const listeners = [...entry.listeners];
			entry.listeners.clear();
			for (const listener of listeners) listener.onError?.(error);
		}
	}

	return {
		acquire(src, onLoad, onError) {
			if (disposed) {
				onError?.(new Error("Media scope disposed"));
				return () => {};
			}
			let entry = entries.get(src);
			if (!entry) {
				entry = {
					src,
					listeners: new Set(),
					controller: new AbortController(),
					url: null,
				};
				entries.set(src, entry);
				void load(entry);
			}
			const listener: Listener = { onLoad, onError };
			entry.listeners.add(listener);
			if (entry.url)
				queueMicrotask(() => {
					if (entry.listeners.has(listener) && entry.url)
						onLoad(entry.url);
				});
			let released = false;
			return () => {
				if (released) return;
				released = true;
				entry.listeners.delete(listener);
				if (entries.get(src) !== entry || entry.listeners.size > 0)
					return;
				entries.delete(src);
				releaseEntry(entry);
			};
		},
		destroy() {
			if (disposed) return;
			disposed = true;
			for (const entry of entries.values()) {
				entry.listeners.clear();
				releaseEntry(entry);
			}
			entries.clear();
		},
		get activeUrls() {
			return activeUrls;
		},
	};
}

const MEDIA_SCOPE = Symbol("cubic-scoped-media");

export function provideScopedMedia(): ScopedMedia {
	const scope = createScopedMedia();
	setContext(MEDIA_SCOPE, scope);
	onDestroy(() => scope.destroy());
	return scope;
}

export function scopedImage() {
	const scope = getContext<ScopedMedia | undefined>(MEDIA_SCOPE);
	return (node: HTMLImageElement, source: string | null | undefined) => {
		let current: string | null = null;
		let currentCancel: (() => void) | null = null;
		let pending: string | null = null;
		let pendingCancel: (() => void) | null = null;
		let generation = 0;
		let disposed = false;

		function cancelPending() {
			generation++;
			pending = null;
			pendingCancel?.();
			pendingCancel = null;
		}

		function replaceCurrent(src: string | null) {
			current = src;
			currentCancel?.();
			currentCancel = null;
		}

		function apply(next: string | null | undefined) {
			const src = next || null;
			if (src === current && pending === null) return;
			if (src === pending) return;
			cancelPending();
			if (src === current) return;
			if (!src) {
				replaceCurrent(null);
				node.removeAttribute("src");
				return;
			}
			if (!scope) {
				replaceCurrent(src);
				node.src = src;
				return;
			}
			const mine = generation;
			pending = src;
			pendingCancel = scope.acquire(
				src,
				(url) => {
					if (disposed || mine !== generation) return;
					const cancel = pendingCancel;
					pending = null;
					pendingCancel = null;
					node.src = url;
					replaceCurrent(src);
					currentCancel = cancel;
				},
				() => {
					if (disposed || mine !== generation) return;
					const cancel = pendingCancel;
					pending = null;
					pendingCancel = null;
					cancel?.();
					node.src = src;
					replaceCurrent(src);
				},
			);
		}

		apply(source);
		return {
			update(next: string | null | undefined) {
				apply(next);
			},
			destroy() {
				disposed = true;
				cancelPending();
				replaceCurrent(null);
				generation++;
				node.removeAttribute("src");
			},
		};
	};
}
