import { t } from "#lib/i18n/index.js";

export function formatBytes(bytes: number) {
	const unit = Math.min(4, Math.floor(Math.log2(Math.max(1, bytes)) / 10));
	return `${(bytes / 1024 ** unit).toLocaleString(undefined, { maximumFractionDigits: 1 })} ${["B", "KiB", "MiB", "GiB", "TiB"][unit]}`;
}

export function sharedUsage(usage: { bytes: number; files: number }) {
	if (usage.files === 0) return t("settings.sharedStorage.empty");
	const size = formatBytes(usage.bytes);
	const files = t("settings.sharedStorage.files", {
		count: usage.files,
	});
	return `${size} · ${files}`;
}

export function cacheUsage(usage: { bytes: number; files: number }) {
	if (usage.files === 0) return t("settings.launcherCache.empty");
	const size = formatBytes(usage.bytes);
	const files = t("settings.sharedStorage.files", {
		count: usage.files,
	});
	return `${size} · ${files}`;
}

export function categoryLabel(name: string) {
	const sharedKey = `settings.sharedStorage.categories.${name}`;
	const sharedLabel = t(sharedKey);
	if (sharedLabel !== sharedKey) return sharedLabel;
	const cacheKey = `settings.launcherCache.categories.${name}`;
	const cacheLabel = t(cacheKey);
	if (cacheLabel !== cacheKey) return cacheLabel;
	return name ? name[0].toLocaleUpperCase() + name.slice(1) : name;
}

export const breakdownColors = [
	"var(--accent)",
	"var(--color-info)",
	"var(--color-success)",
	"var(--color-warning)",
	"var(--color-error)",
	"var(--text-muted)",
];

export function breakdownColor(index: number) {
	return breakdownColors[index % breakdownColors.length];
}
