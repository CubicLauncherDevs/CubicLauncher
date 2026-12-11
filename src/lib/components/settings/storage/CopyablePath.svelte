<script lang="ts">
	import { onDestroy } from "svelte";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
	import "./storage.css";

	let { path }: { path: string } = $props();

	let copied = $state(false);
	let copyTimer: ReturnType<typeof setTimeout> | undefined;

	async function copyPath() {
		try {
			await navigator.clipboard.writeText(path);
			copied = true;
			clearTimeout(copyTimer);
			copyTimer = setTimeout(() => {
				copied = false;
			}, 1800);
		} catch {
			// Clipboard unavailable; leave the button unchanged.
		}
	}

	onDestroy(() => clearTimeout(copyTimer));
</script>

<div class="path-line">
	<Icon name="instance:folder" size={13} class="path-icon" />
	<code class="path" title={path}>{path}</code>
	<button
		type="button"
		class="copy-btn"
		class:copied
		aria-label={copied
			? t("settings.storage.copied")
			: t("settings.storage.copyPath")}
		title={copied
			? t("settings.storage.copied")
			: t("settings.storage.copyPath")}
		onclick={copyPath}
	>
		<Icon name={copied ? "ui:check" : "ui:copy"} size={13} />
		<span
			>{copied
				? t("settings.storage.copied")
				: t("settings.storage.copyPath")}</span
		>
	</button>
</div>
