<script lang="ts">
	import { onDestroy } from "svelte";
	import { open } from "@tauri-apps/plugin-dialog";
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
	import {
		getInstancesDirInfo,
		changeInstancesDir,
		resetInstancesDir,
		cancelInstancesDirChange,
		type InstancesDirInfo,
		type InstancesMoveProgress,
	} from "#lib/api/storageLocation.js";
	import { formatBytes } from "#lib/utils/storageFormat.js";
	import CopyablePath from "./CopyablePath.svelte";
	import "./storage.css";

	let info = $state<InstancesDirInfo | null>(null);
	let loading = $state(true);
	let moving = $state(false);
	let cancelling = $state(false);
	let error = $state("");
	let progress = $state<InstancesMoveProgress | null>(null);
	let result = $state<{ moved: number; failed: string[] } | null>(null);
	let destroyed = false;

	const percent = $derived(
		progress && progress.bytes_total > 0
			? Math.min(
					100,
					Math.round(
						(progress.bytes_current / progress.bytes_total) * 100,
					),
				)
			: 0,
	);

	async function refresh() {
		if (!info) loading = true;
		try {
			info = await getInstancesDirInfo();
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	async function pick() {
		if (moving) return;
		error = "";
		try {
			const path = await open({
				directory: true,
				multiple: false,
				title: t("settings.storage.pickTitle"),
			});
			if (typeof path === "string" && !destroyed) {
				await move(() => changeInstancesDir(path, onProgress));
			}
		} catch (e) {
			error = String(e);
		}
	}

	function reset() {
		if (moving) return;
		error = "";
		void move(() => resetInstancesDir(onProgress));
	}

	function onProgress(value: InstancesMoveProgress) {
		if (!destroyed) progress = value;
	}

	async function move(
		operation: () => Promise<{ moved: number; failed: string[] }>,
	) {
		moving = true;
		progress = null;
		result = null;
		error = "";
		try {
			result = await operation();
			await refresh();
		} catch (e) {
			error = String(e);
		} finally {
			if (!destroyed) {
				moving = false;
				progress = null;
			}
		}
	}

	async function cancel() {
		if (cancelling) return;
		cancelling = true;
		try {
			await cancelInstancesDirChange();
		} finally {
			cancelling = false;
		}
	}

	onDestroy(() => {
		destroyed = true;
	});

	void refresh();
</script>

{#if loading}
	<section class="storage-group" aria-busy="true">
		<header class="group-header">
			<h4 class="group-title">
				<Icon name="instance:folder" size={15} />
				{t("settings.storage.instancesTitle")}
			</h4>
		</header>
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
				<span class="sk-block sk-line sk-line-sm" style="width: 26%"
				></span>
			</div>
		</div>
		<span class="sk-sr-only" role="status">{t("common.loading")}</span>
	</section>
{:else if info}
	<section class="storage-group" aria-busy={moving}>
		<header class="group-header">
			<h4 class="group-title">
				<Icon name="instance:folder" size={15} />
				{t("settings.storage.instancesTitle")}
				<span
					class="instance-count"
					aria-label={`${info.instance_count} ${t("settings.storage.instanceCount").toLocaleLowerCase()}`}
				>
					{info.instance_count}
				</span>
				<span
					class="location-state"
					class:custom={Boolean(info.custom_dir)}
				>
					· {info.custom_dir
						? t("settings.storage.customLocation")
						: t("settings.storage.defaultLocation")}
				</span>
			</h4>
			<p class="hint">{t("settings.storage.description")}</p>
		</header>

		<div class="field">
			<CopyablePath path={info.current_dir} />
		</div>

		{#if moving}
			<div class="progress-block" role="status" aria-live="polite">
				<div class="progress-head">
					<strong>
						{#if progress}
							{t("settings.storage.progress", {
								index: progress.instance_index,
								count: progress.instance_count,
							})}
							· {progress.instance_name}
						{:else}
							{t("settings.storage.preparing")}
						{/if}
					</strong>
					{#if progress && progress.bytes_total > 0}
						<span class="progress-percent">{percent}%</span>
					{/if}
				</div>
				{#if progress}
					<div class="progress-meta">
						<span>
							{progress.strategy === "copy"
								? t("settings.storage.copyingFallback")
								: t("settings.storage.linking")}
						</span>
						{#if progress.bytes_total > 0}
							<span class="progress-bytes">
								{formatBytes(progress.bytes_current)} /
								{formatBytes(progress.bytes_total)}
							</span>
						{/if}
					</div>
					<progress
						class="move-progress"
						max="100"
						value={progress.bytes_total > 0 ? percent : undefined}
						aria-label={t("settings.storage.linking")}
					></progress>
					{#if progress.file}
						<small class="path progress-file" title={progress.file}
							>{progress.file}</small
						>
					{/if}
				{:else}
					<progress
						class="move-progress"
						aria-label={t("settings.storage.preparing")}
					></progress>
				{/if}
				<div class="progress-actions">
					<button
						type="button"
						class="btn secondary"
						disabled={cancelling}
						onclick={cancel}
					>
						{cancelling
							? t("settings.storage.cancelling")
							: t("common.cancel")}
					</button>
				</div>
			</div>
		{:else if result}
			<div
				class="status-message"
				class:success={result.failed.length === 0}
				class:warning={result.failed.length > 0}
				role="status"
			>
				<Icon
					name={result.failed.length === 0
						? "ui:check-circle"
						: "ui:error"}
					size={15}
					class="status-icon"
				/>
				<div class="status-body">
					{#if result.failed.length === 0}
						<span
							>{t("settings.storage.done", {
								count: result.moved,
							})}</span
						>
					{:else}
						<span>
							{t("settings.storage.partial", {
								failed: result.failed.length,
							})}
						</span>
						<ul class="failure-list">
							{#each result.failed as failure (failure)}
								<li class="path" title={failure}>
									{failure}
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			</div>
		{/if}

		{#if error}
			<div class="status-message error" role="alert">
				<Icon name="ui:error" size={15} class="status-icon" />
				<span class="status-body">{error}</span>
			</div>
		{/if}

		<div class="actions instance-actions">
			<button
				type="button"
				class="btn primary"
				disabled={moving}
				onclick={pick}
			>
				<Icon name="instance:folder" size={15} />
				<span>{t("settings.storage.change")}</span>
			</button>
			{#if info.custom_dir}
				<button
					type="button"
					class="btn secondary"
					disabled={moving}
					onclick={reset}
				>
					<Icon name="ui:refresh" size={15} />
					<span>{t("settings.storage.reset")}</span>
				</button>
			{/if}
		</div>
	</section>
{:else if error}
	<p class="status-message error" role="alert">
		<Icon name="ui:error" size={15} class="status-icon" />
		<span class="status-body">{error}</span>
	</p>
{/if}

<style>
	.instance-count {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 20px;
		padding: 2px 6px;
		border-radius: var(--border-radius-pill);
		background: var(--surface-hover);
		color: var(--text-secondary);
		font-size: 0.68rem;
		font-weight: 600;
	}

	.instance-actions {
		flex-wrap: nowrap;
	}

	.instance-actions .btn {
		flex: 1 1 0;
		min-width: 0;
		padding-inline: 8px;
		white-space: nowrap;
	}

	.instance-actions .btn span {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.progress-block {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}

	.progress-head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 10px;
		color: var(--text-primary);
		font-size: 0.78rem;
	}

	.progress-head strong {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.progress-percent {
		flex-shrink: 0;
		color: var(--accent);
		font-size: 0.72rem;
		font-variant-numeric: tabular-nums;
		font-weight: 700;
	}

	.progress-meta {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 4px 12px;
		color: var(--text-muted);
		font-size: 0.68rem;
	}

	.progress-bytes {
		font-variant-numeric: tabular-nums;
	}

	.progress-file {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.progress-actions {
		display: flex;
		justify-content: flex-end;
	}

	.failure-list {
		display: flex;
		flex-direction: column;
		gap: 2px;
		margin: 0;
		padding-left: 16px;
	}

	.failure-list .path {
		overflow-wrap: anywhere;
		color: inherit;
		font-size: 0.68rem;
		white-space: normal;
	}
</style>
