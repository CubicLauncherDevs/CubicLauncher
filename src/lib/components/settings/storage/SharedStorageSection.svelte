<script lang="ts">
	import { onDestroy } from "svelte";
	import { ask, open } from "@tauri-apps/plugin-dialog";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
	import Loading from "#lib/icons/Loading.svelte";
	import {
		getSharedDirInfo,
		purgeSharedDir,
		changeSharedDir,
		resetSharedDir,
		type SharedDirInfo,
	} from "#lib/api/storageLocation.js";
	import {
		breakdownColor,
		categoryLabel,
		formatBytes,
		sharedUsage,
	} from "#lib/utils/storageFormat.js";
	import CopyablePath from "./CopyablePath.svelte";
	import "./storage.css";

	let sharedInfo = $state<SharedDirInfo | null>(null);
	let sharedLoading = $state(true);
	let sharedBusy = $state(false);
	let sharedError = $state("");
	let sharedResult = $state("");
	let destroyed = false;

	async function refreshShared() {
		if (!sharedInfo) sharedLoading = true;
		try {
			sharedInfo = await getSharedDirInfo();
		} catch (e) {
			sharedError = String(e);
		} finally {
			sharedLoading = false;
		}
	}

	async function purgeShared() {
		if (sharedBusy || !sharedInfo) return;
		sharedError = "";
		sharedResult = "";
		try {
			const confirmed = await ask(
				t("settings.sharedStorage.purgeConfirmDesc", {
					size: sharedUsage(sharedInfo.total),
				}),
				{
					title: t("settings.sharedStorage.purgeConfirmTitle"),
					kind: "warning",
					okLabel: t("settings.sharedStorage.purge"),
					cancelLabel: t("common.cancel"),
				},
			);
			if (!confirmed) return;
			sharedBusy = true;
			const usage = await purgeSharedDir();
			sharedResult = t("settings.sharedStorage.purged", {
				size: formatBytes(usage.bytes),
				files: usage.files,
			});
			await refreshShared();
		} catch (e) {
			sharedError = String(e);
		} finally {
			sharedBusy = false;
		}
	}

	async function pickShared() {
		if (sharedBusy) return;
		sharedError = "";
		sharedResult = "";
		try {
			const path = await open({
				directory: true,
				multiple: false,
				title: t("settings.sharedStorage.pickTitle"),
			});
			if (typeof path !== "string" || destroyed) return;
			const confirmed = await ask(
				t("settings.sharedStorage.changeConfirmDesc"),
				{
					title: t("settings.sharedStorage.changeConfirmTitle"),
					kind: "warning",
					okLabel: t("settings.sharedStorage.change"),
					cancelLabel: t("common.cancel"),
				},
			);
			if (!confirmed) return;
			sharedBusy = true;
			const usage = await changeSharedDir(path);
			sharedResult = t("settings.sharedStorage.changed", {
				size: formatBytes(usage.bytes),
			});
			await refreshShared();
		} catch (e) {
			sharedError = String(e);
		} finally {
			sharedBusy = false;
		}
	}

	async function resetShared() {
		if (sharedBusy) return;
		sharedError = "";
		sharedResult = "";
		try {
			sharedBusy = true;
			const usage = await resetSharedDir();
			sharedResult = t("settings.sharedStorage.changed", {
				size: formatBytes(usage.bytes),
			});
			await refreshShared();
		} catch (e) {
			sharedError = String(e);
		} finally {
			sharedBusy = false;
		}
	}

	onDestroy(() => {
		destroyed = true;
	});

	void refreshShared();
</script>

<section class="storage-group" aria-busy={sharedBusy}>
	<header class="group-header">
		<h4 class="group-title">
			<Icon name="instance:database" size={15} />
			{t("settings.sharedStorage.title")}
			{#if sharedInfo}
				<span
					class="location-state"
					class:custom={Boolean(sharedInfo.custom_dir)}
				>
					· {sharedInfo.custom_dir
						? t("settings.storage.customLocation")
						: t("settings.storage.defaultLocation")}
				</span>
			{/if}
		</h4>
		<p class="hint">{t("settings.sharedStorage.description")}</p>
	</header>

	{#if sharedLoading}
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
			<div class="breakdown-skeleton">
				<span class="sk-block sk-line sk-line-sm" style="width: 22%"
				></span>
				<span class="sk-block usage-stack-skeleton"></span>
				{#each { length: 3 } as _, index (index)}
					<div class="breakdown-row-skeleton">
						<span class="sk-block breakdown-dot-skeleton"></span>
						<span
							class="sk-block sk-line sk-line-sm"
							style="width: 44%"
						></span>
					</div>
				{/each}
			</div>
		</div>
		<span class="sk-sr-only" role="status">{t("common.loading")}</span>
	{:else if sharedInfo}
		<div class="field">
			<span class="field-label"
				>{t("settings.sharedStorage.currentDir")}</span
			>
			<CopyablePath path={sharedInfo.current_dir} />
		</div>

		<div class="meta-line">
			<span class="meta-value">{formatBytes(sharedInfo.total.bytes)}</span
			>
			<span class="meta-label">{t("settings.sharedStorage.usage")}</span>
			<span class="meta-separator">·</span>
			<span class="meta-label"
				>{t("settings.sharedStorage.files", {
					count: sharedInfo.total.files,
				})}</span
			>
		</div>

		{#if sharedInfo.breakdown.length > 0}
			<div class="breakdown">
				<span class="field-label"
					>{t("settings.sharedStorage.breakdownTitle")}</span
				>
				<div class="breakdown-list">
					<div class="usage-stack" aria-hidden="true">
						{#each sharedInfo.breakdown as [name, usage], index (name)}
							<span
								class="usage-segment"
								style={`width: ${sharedInfo.total.bytes > 0 ? (usage.bytes / sharedInfo.total.bytes) * 100 : 0}%; background: ${breakdownColor(index)}`}
								title={`${categoryLabel(name)}: ${formatBytes(usage.bytes)}`}
							></span>
						{/each}
					</div>
					{#each sharedInfo.breakdown as [name, usage], index (name)}
						<div class="breakdown-legend-row">
							<div class="breakdown-legend-name">
								<span
									class="breakdown-dot"
									style={`background: ${breakdownColor(index)}`}
									aria-hidden="true"
								></span>
								<span class="breakdown-name"
									>{categoryLabel(name)}</span
								>
							</div>
							<span class="breakdown-value">
								{formatBytes(usage.bytes)} ·
								{t("settings.sharedStorage.files", {
									count: usage.files,
								})}
							</span>
						</div>
					{/each}
				</div>
			</div>
		{:else}
			<p class="empty-hint">
				<Icon name="instance:database" size={13} />
				{t("settings.sharedStorage.empty")}
			</p>
		{/if}

		{#if sharedBusy}
			<p class="status-line" role="status">
				<Loading size={13} class="state-spinner" />
				{t("settings.sharedStorage.working")}
			</p>
		{:else if sharedResult}
			<div class="status-message success" role="status">
				<Icon name="ui:check-circle" size={15} class="status-icon" />
				<span class="status-body">{sharedResult}</span>
			</div>
		{/if}

		{#if sharedError}
			<div class="status-message error" role="alert">
				<Icon name="ui:error" size={15} class="status-icon" />
				<span class="status-body">{sharedError}</span>
			</div>
		{/if}

		<div class="actions">
			<button
				type="button"
				class="btn primary"
				disabled={sharedBusy}
				onclick={pickShared}
			>
				<Icon name="instance:folder" size={15} />
				{t("settings.sharedStorage.change")}
			</button>
			{#if sharedInfo.custom_dir}
				<button
					type="button"
					class="btn secondary"
					disabled={sharedBusy}
					onclick={resetShared}
				>
					<Icon name="ui:refresh" size={15} />
					{t("settings.sharedStorage.reset")}
				</button>
			{/if}
			<button
				type="button"
				class="btn danger"
				disabled={sharedBusy}
				onclick={purgeShared}
			>
				<Icon name="ui:trash" size={15} />
				{t("settings.sharedStorage.purge")}
			</button>
		</div>
	{/if}
</section>

<style>
	.breakdown-legend-row,
	.breakdown-legend-name {
		display: flex;
		align-items: center;
	}

	.breakdown-legend-row {
		justify-content: space-between;
		gap: 12px;
	}

	.breakdown-legend-name {
		min-width: 0;
		gap: 8px;
	}

	.breakdown-dot {
		width: 8px;
		height: 8px;
		flex: 0 0 8px;
		border-radius: 50%;
	}

	.usage-stack {
		display: flex;
		width: 100%;
		height: 10px;
		gap: 0;
		overflow: hidden;
		border-radius: var(--border-radius-pill);
		background: var(--bg-input);
	}

	.usage-segment {
		flex: 0 0 auto;
		box-sizing: border-box;
		min-width: 0;
		transition: width 180ms ease;
	}

	.usage-segment + .usage-segment {
		border-left: 2px solid var(--bg-input);
	}

	.empty-hint {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0;
		color: var(--text-muted);
		font-size: 0.75rem;
	}

	.status-line {
		display: flex;
		align-items: center;
		gap: 7px;
		margin: 0;
		color: var(--text-muted);
		font-size: 0.75rem;
	}

	.breakdown-skeleton {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.breakdown-row-skeleton {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.usage-stack-skeleton {
		width: 100%;
		height: 10px;
		border-radius: var(--border-radius-pill);
	}

	.breakdown-dot-skeleton {
		width: 8px;
		height: 8px;
		flex: 0 0 8px;
		border-radius: 50%;
	}
</style>
