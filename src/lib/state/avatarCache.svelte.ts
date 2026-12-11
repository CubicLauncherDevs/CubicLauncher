import { convertFileSrc } from "@tauri-apps/api/core";
import { SvelteMap } from "svelte/reactivity";
import { getAvatarImage } from "#lib/api/cubicApi.js";

const OFFLINE_AVATAR = "/images/offline-avatar.png";

interface CacheEntry {
	// Imagen lista para usar como src, nunca HTML inline.
	image: string;
	fetchedAt: number;
}

const cache = new SvelteMap<string, CacheEntry>();
const MAX = 50;
const TTL_MS = 5 * 60 * 1000; // 5 minutos

interface PendingAvatar {
	controller: AbortController;
	promise: Promise<string>;
}

// Request handles are not UI state. Share both native and fallback requests.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const pendingFetches = new Map<string, PendingAvatar>();

/**
 * Versiones reactivas de avatar por UUID.
 * Se incrementan tras cambiar la skin para forzar recarga de heads.
 */
export const avatarVersions = new SvelteMap<string, number>();

function cacheKey(uuid: string, version: number): string {
	return `${uuid}@${version}`;
}

function getCacheEntry(key: string): CacheEntry | undefined {
	const entry = cache.get(key);
	if (entry && Date.now() - entry.fetchedAt >= TTL_MS) {
		cache.delete(key);
		return undefined;
	}
	return entry;
}

export function getAvatar(url: string): string | undefined {
	return getCacheEntry(url)?.image;
}

export function setAvatar(url: string, image: string): void {
	// Refreshing an existing entry must not evict an unrelated avatar.
	cache.delete(url);
	if (cache.size >= MAX) {
		const first = cache.keys().next();
		if (!first.done) cache.delete(first.value);
	}
	cache.set(url, { image, fetchedAt: Date.now() });
}

export function invalidateAvatarCache(url: string) {
	cache.delete(url);
}

export function invalidateAvatarFor(uuid: string) {
	const prefix = `${uuid}@`;
	for (const [key, pending] of pendingFetches) {
		if (key.startsWith(prefix)) {
			pending.controller.abort();
			pendingFetches.delete(key);
		}
	}
	for (const key of cache.keys()) {
		if (key.startsWith(prefix)) cache.delete(key);
	}
}

export function getAvatarVersion(uuid: string): number {
	return avatarVersions.get(uuid) ?? 0;
}

export function bumpAvatarVersion(uuid: string): number {
	const next = (avatarVersions.get(uuid) ?? 0) + 1;
	avatarVersions.set(uuid, next);
	// Discard old requests and cached textures before loading the new skin.
	invalidateAvatarFor(uuid);
	return next;
}

export const EMPTY_AVATAR = "";

export async function fetchAvatarSrc(
	uuid: string,
	userType: string,
): Promise<string> {
	if (userType === "Cracked") {
		return OFFLINE_AVATAR;
	}

	if (!uuid) {
		return EMPTY_AVATAR;
	}

	const version = getAvatarVersion(uuid);
	const key = cacheKey(uuid, version);
	const cached = getCacheEntry(key);
	if (cached) return cached.image;

	const pending = pendingFetches.get(key);
	if (pending) return pending.promise;

	const controller = new AbortController();
	const promise = loadAvatar(uuid, controller.signal)
		.then((image) => {
			// Native requests cannot be aborted; reject results invalidated in flight.
			if (
				controller.signal.aborted ||
				getAvatarVersion(uuid) !== version
			) {
				return EMPTY_AVATAR;
			}
			if (image) setAvatar(key, image);
			return image;
		})
		.finally(() => {
			// An invalidation may already have started a replacement request.
			if (pendingFetches.get(key)?.controller === controller) {
				pendingFetches.delete(key);
			}
		});
	pendingFetches.set(key, { controller, promise });
	return promise;
}

async function loadAvatar(uuid: string, signal: AbortSignal): Promise<string> {
	try {
		const image = await getAvatarImage(uuid);
		return image ? convertFileSrc(image) : OFFLINE_AVATAR;
	} catch (error) {
		if (signal.aborted) return EMPTY_AVATAR;
		console.error(`Error cargando avatar de ${uuid}:`, error);
		return OFFLINE_AVATAR;
	}
}
