<script lang="ts">
	import { ask } from "@tauri-apps/plugin-dialog";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
	import {
		getLauncherCacheInfo,
		purgeLauncherCache,
		type LauncherCacheInfo,
	} from "#lib/api/storageLocation.js";
	import {
		cacheUsage,
		categoryLabel,
		formatBytes,
	} from "#lib/utils/storageFormat.js";
	import CopyablePath from "./CopyablePath.svelte";
	import "./storage.css";

	let cacheInfo = $state<LauncherCacheInfo | null>(null);
	let cacheLoading = $state(true);
	let cacheBusy = $state(false);
	let cacheError = $state("");
	let cacheResult = $state("");

	async function refreshCache() {
		if (!cacheInfo) cacheLoading = true;
		try {
			cacheInfo = await getLauncherCacheInfo();
		} catch (e) {
			cacheError = String(e);
		} finally {
			cacheLoading = false;
		}
	}

	async function purgeCache() {
		if (cacheBusy || !cacheInfo) return;
		cacheError = "";
		cacheResult = "";
		try {
			const confirmed = await ask(
				t("settings.launcherCache.purgeConfirmDesc", {
					size: cacheUsage(cacheInfo.total),
				}),
				{
					title: t("settings.launcherCache.purgeConfirmTitle"),
					kind: "warning",
					okLabel: t("settings.launcherCache.purge"),
					cancelLabel: t("common.cancel"),
				},
			);
			if (!confirmed) return;
			cacheBusy = true;
			const usage = await purgeLauncherCache();
			cacheResult = t("settings.launcherCache.purged", {
				size: formatBytes(usage.bytes),
				files: usage.files,
			});
			await refreshCache();
		} catch (e) {
			cacheError = String(e);
		} finally {
			cacheBusy = false;
		}
	}

	void refreshCache();
</script>

<section class="storage-group" aria-busy={cacheBusy}>
	<header class="group-header">
		<h4 class="group-title">
			<Icon name="instance:box" size={15} />
			{t("settings.launcherCache.title")}
		</h4>
		<p class="hint">{t("settings.launcherCache.description")}</p>
	</header>

	{#if cacheLoading}
		<div class="storage-skeleton sk-delayed" aria-hidden="true">
			<div class="field">
				<span class="sk-block sk-line sk-line-sm" style="width: 30%"
				></span>
				<div class="path-line">
					<span class="sk-block path-icon-skeleton"></span>
					<span class="sk-block path-value-skeleton"></span>
					<span class="sk-block copy-skeleton"></span>
				</div>
			</div>
			<div class="meta-line">
				<span class="sk-block sk-line sk-line-sm" style="width: 52%"
				></span>
			</div>
		</div>
		<span class="sk-sr-only" role="status">{t("common.loading")}</span>
	{:else if cacheInfo}
		<div class="field">
			<span class="field-label"
				>{t("settings.sharedStorage.currentDir")}</span
			>
			<CopyablePath path={cacheInfo.dir} />
		</div>

		<div class="meta-line">
			<span class="meta-value">{formatBytes(cacheInfo.total.bytes)}</span>
			<span class="meta-label">{t("settings.sharedStorage.usage")}</span>
			<span class="meta-separator">·</span>
			<span class="meta-label"
				>{t("settings.sharedStorage.files", {
					count: cacheInfo.total.files,
				})}</span
			>
		</div>

		{#if cacheInfo.breakdown.length > 0}
			<div class="breakdown">
				<span class="field-label"
					>{t("settings.sharedStorage.breakdownTitle")}</span
				>
				<div class="breakdown-list">
					{#each cacheInfo.breakdown as [name, usage] (name)}
						<div class="breakdown-row">
							<div class="breakdown-head">
								<span class="breakdown-name"
									>{categoryLabel(name)}</span
								>
								<span class="breakdown-value">
									{formatBytes(usage.bytes)} ·
									{t("settings.sharedStorage.files", {
										count: usage.files,
									})}
								</span>
							</div>
							<progress
								class="usage-bar"
								max={Math.max(1, cacheInfo.total.bytes)}
								value={usage.bytes}
								aria-label={`${categoryLabel(name)}: ${formatBytes(usage.bytes)}`}
							></progress>
						</div>
					{/each}
				</div>
			</div>
		{/if}

		{#if cacheResult}
			<div class="status-message success" role="status">
				<Icon name="ui:check" size={15} class="status-icon" />
				<span class="status-body">{cacheResult}</span>
			</div>
		{/if}

		{#if cacheError}
			<div class="status-message error" role="alert">
				<Icon name="ui:error" size={15} class="status-icon" />
				<span class="status-body">{cacheError}</span>
			</div>
		{/if}

		<div class="actions">
			<button
				type="button"
				class="btn danger"
				disabled={cacheBusy || cacheInfo.total.files === 0}
				onclick={purgeCache}
			>
				<Icon name="ui:trash" size={15} />
				{t("settings.launcherCache.purge")}
			</button>
		</div>
	{/if}
</section>

<style>
	.breakdown-row {
		display: flex;
		flex-direction: column;
		gap: 5px;
	}

	.breakdown-head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
	}

	@container (max-width: 360px) {
		.breakdown-head {
			align-items: flex-start;
			flex-direction: column;
			gap: 2px;
		}
	}
</style>
