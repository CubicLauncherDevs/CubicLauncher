/**
 * Caché en memoria de perfiles de skin. Los paneles de skin se desmontan al
 * cerrar el perfil, así que sin esto cada apertura vuelve a pedir el perfil a
 * Mojang/Ely.by y puede terminar en un 429.
 */

const TTL_MS = 5 * 60 * 1000;

/** Espera antes de la carga inicial: abrir y cerrar rápido no dispara requests. */
export const SKIN_PROFILE_DEBOUNCE_MS = 250;

interface CacheEntry {
	value: unknown;
	expiresAt: number;
}

const entries = new Map<string, CacheEntry>();
const pending = new Map<string, Promise<unknown>>();

export function peekSkinProfile<T>(key: string): T | undefined {
	const entry = entries.get(key);
	if (!entry) return undefined;
	if (entry.expiresAt <= Date.now()) {
		entries.delete(key);
		return undefined;
	}
	return entry.value as T;
}

export function loadSkinProfile<T>(
	key: string,
	load: () => Promise<T>,
	force = false,
): Promise<T> {
	if (!force) {
		const cached = peekSkinProfile<T>(key);
		if (cached !== undefined) return Promise.resolve(cached);
	}

	// Coalesce requests even after a forced reload: two panels for the same
	// account must not hit the API twice.
	const inFlight = pending.get(key);
	if (inFlight) return inFlight as Promise<T>;

	const promise = load()
		.then((value) => {
			// Un error resuelto como null no debe quedar cacheado por cinco minutos.
			if (value != null) {
				entries.set(key, { value, expiresAt: Date.now() + TTL_MS });
			}
			return value;
		})
		.finally(() => {
			if (pending.get(key) === promise) pending.delete(key);
		});
	pending.set(key, promise);
	return promise;
}
