<script lang="ts">
	import InstancesStorageSection from "./storage/InstancesStorageSection.svelte";
	import SharedStorageSection from "./storage/SharedStorageSection.svelte";
	import LauncherCacheSection from "./storage/LauncherCacheSection.svelte";
	import "./storage/storage.css";
</script>

<div class="storage">
	<InstancesStorageSection />
	<SharedStorageSection />
	<LauncherCacheSection />
</div>
