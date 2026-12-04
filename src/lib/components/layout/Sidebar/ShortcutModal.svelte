<script lang="ts">
	import ModalBase from "#lib/components/layout/ModalBase.svelte";
	import Icon from "#lib/icons/Icon.svelte";
	import {
		createInstanceShortcut,
		deleteInstanceShortcut,
		listInstanceShortcuts,
		type ShortcutEntry,
		type ShortcutTarget,
	} from "#lib/api/cubicApi.js";
	import { t } from "#lib/i18n/index.js";
	import { showErrorParsed, showSuccess } from "#lib/state/state.svelte.js";
	import type { InstanceDto } from "#lib/types/types.js";

	let {
		open = $bindable(),
		instance,
	}: { open: boolean; instance: InstanceDto } = $props();

	let desktop = $state(true);
	let applications = $state(true);
	let working = $state(false);
	let loading = $state(true);
	let deletingPath = $state<string | null>(null);
	let existing = $state<ShortcutEntry[]>([]);

	const targets = $derived(
		[
			desktop ? ("desktop" satisfies ShortcutTarget) : null,
			applications ? ("applications" satisfies ShortcutTarget) : null,
		].filter((target): target is ShortcutTarget => target !== null),
	);

	$effect(() => {
		if (!open) return;
		void load(instance.uuid);
	});

	async function load(uuid: string) {
		loading = true;
		try {
			existing = await listInstanceShortcuts(uuid);
		} catch (error) {
			showErrorParsed(error);
		} finally {
			loading = false;
		}
	}

	async function create() {
		if (working || targets.length === 0) return;
		working = true;
		try {
			await createInstanceShortcut(instance.uuid, targets);
			showSuccess(
				t("shortcut.createdTitle"),
				t("shortcut.createdMessage", { name: instance.name }),
			);
			await load(instance.uuid);
		} catch (error) {
			showErrorParsed(error);
		} finally {
			working = false;
		}
	}

	async function remove(entry: ShortcutEntry) {
		if (working || deletingPath) return;
		deletingPath = entry.path;
		try {
			await deleteInstanceShortcut(instance.uuid, entry.path);
			existing = existing.filter((item) => item.path !== entry.path);
			showSuccess(
				t("shortcut.deletedTitle"),
				t("shortcut.deletedMessage", { name: entry.label }),
			);
		} catch (error) {
			showErrorParsed(error);
		} finally {
			deletingPath = null;
		}
	}
</script>

<ModalBase
	bind:open
	title={t("shortcut.title")}
	width="480px"
	closeDisabled={working}
>
	<p class="hint">{t("shortcut.description")}</p>
	<div class="targets">
		<label class="target" class:selected={desktop} class:disabled={working}>
			<input type="checkbox" bind:checked={desktop} disabled={working} />
			<span class="target-copy">
				<strong>{t("shortcut.desktop")}</strong>
				<small>{t("shortcut.desktopHint")}</small>
			</span>
		</label>
		<label
			class="target"
			class:selected={applications}
			class:disabled={working}
		>
			<input
				type="checkbox"
				bind:checked={applications}
				disabled={working}
			/>
			<span class="target-copy">
				<strong>{t("shortcut.applications")}</strong>
				<small>{t("shortcut.applicationsHint")}</small>
			</span>
		</label>
	</div>

	<section class="panel">
		<div class="panel-head">
			<span class="panel-icon"
				><Icon name="instance:external-link" size={18} /></span
			>
			<div class="panel-heading">
				<strong>{t("shortcut.existing")}</strong>
				<span class="panel-count" aria-live="polite">
					{#if loading}
						{t("shortcut.loading")}
					{:else}
						{t("shortcut.count", { count: existing.length })}
					{/if}
				</span>
			</div>
		</div>
		{#if existing.length > 0}
			<ul class="existing-list">
				{#each existing as entry (entry.path)}
					<li class="existing-item">
						<span class="existing-copy">
							<strong>{entry.label}</strong>
							<span>
								{entry.target === "desktop"
									? t("shortcut.desktop")
									: t("shortcut.applications")}
							</span>
						</span>
						<button
							type="button"
							class="action-btn delete"
							disabled={working || deletingPath !== null}
							aria-label={t("shortcut.delete")}
							title={t("shortcut.delete")}
							onclick={() => remove(entry)}
						>
							<Icon name="ui:trash" size={16} />
						</button>
					</li>
				{/each}
			</ul>
		{:else if !loading}
			<p class="empty">{t("shortcut.none")}</p>
		{/if}
	</section>

	{#snippet footer()}
		<div class="footer-actions">
			<button
				type="button"
				class="btn-secondary"
				disabled={working}
				onclick={() => (open = false)}
			>
				{t("shortcut.cancel")}
			</button>
			<button
				type="button"
				class="btn-primary"
				disabled={working || targets.length === 0}
				onclick={create}
			>
				<Icon name="ui:check" size={16} />
				{t("shortcut.create")}
			</button>
		</div>
	{/snippet}
</ModalBase>

<style>
	.hint {
		margin: 0;
		color: var(--text-secondary);
		font-size: 0.72rem;
		line-height: 1.5;
	}
	.targets {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	.target {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		padding: 12px;
		border: 1px solid var(--border);
		border-radius: var(--border-radius-lg, 8px);
		background: var(--bg-card);
		cursor: pointer;
		transition:
			border-color var(--transition-normal) ease,
			background var(--transition-normal) ease;
	}
	.target:hover {
		border-color: var(--text-muted);
	}
	.target.selected {
		border-color: rgba(var(--accent-rgb), 0.35);
		background: rgba(var(--accent-rgb), 0.07);
	}
	.target.disabled {
		opacity: var(--disabled-opacity, 0.5);
		cursor: not-allowed;
	}
	.target input[type="checkbox"] {
		appearance: none;
		-webkit-appearance: none;
		position: relative;
		width: 18px;
		height: 18px;
		flex-shrink: 0;
		margin: 0;
		background: var(--bg-input);
		border: 1px solid var(--border);
		border-radius: var(--border-radius-sm);
		cursor: pointer;
		transition:
			background var(--transition-fast) ease,
			border-color var(--transition-fast) ease;
	}
	.target input[type="checkbox"]:hover:not(:disabled) {
		border-color: var(--text-muted);
	}
	.target input[type="checkbox"]:checked {
		background: var(--accent);
		border-color: var(--accent);
	}
	.target input[type="checkbox"]:checked::after {
		content: "✓";
		position: absolute;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		color: var(--accent-text);
		font-size: 11px;
		font-weight: 800;
		line-height: 1;
	}
	.target input[type="checkbox"]:disabled {
		cursor: not-allowed;
	}
	.target input[type="checkbox"]:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 3px;
	}
	.target-copy {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.target-copy strong {
		color: var(--text-primary);
		font-size: 0.875rem;
		font-weight: 600;
	}
	.target-copy small {
		color: var(--text-secondary);
		font-size: 0.75rem;
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 16px;
		border: 1px solid var(--border);
		border-radius: var(--border-radius-lg, 8px);
		background: var(--bg-card);
	}
	.panel-head {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.panel-icon {
		display: grid;
		place-items: center;
		flex-shrink: 0;
		width: 34px;
		height: 34px;
		border: 1px solid rgba(var(--accent-rgb), 0.15);
		border-radius: var(--border-radius-lg, 8px);
		background: rgba(var(--accent-rgb), 0.07);
		color: var(--accent);
	}
	.panel-heading {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.panel-heading strong {
		color: var(--text-primary);
		font-size: 0.9rem;
		font-weight: 600;
	}
	.panel-count {
		color: var(--text-secondary);
		font-size: 0.72rem;
	}
	.existing-list {
		display: flex;
		flex-direction: column;
		gap: 6px;
		max-height: 180px;
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: auto;
	}
	.existing-item {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 8px 8px 12px;
		border: 1px solid var(--border);
		border-radius: var(--border-radius-sm);
		background: var(--bg-input);
	}
	.existing-copy {
		display: flex;
		flex-direction: column;
		gap: 1px;
		min-width: 0;
		margin-right: auto;
	}
	.existing-copy strong {
		overflow: hidden;
		color: var(--text-primary);
		font-size: 0.8rem;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.existing-copy span {
		color: var(--text-secondary);
		font-size: 0.7rem;
	}
	.empty {
		margin: 0;
		color: var(--text-secondary);
		font-size: 0.75rem;
	}
	.footer-actions {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 10px;
		width: 100%;
	}
	.footer-actions button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
	}
</style>
