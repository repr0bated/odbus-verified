<script lang="ts">
  // The sealed /models surface: set the chat mode and the model the backend uses. Nothing else.
  import ModelModePicker from '../../lib/shell/ModelModePicker.svelte';
  import { session } from '../../lib/app/connect';
</script>
<div class="page"><ModelModePicker session={$session} /></div>
<style>
  .page { height: 100%; overflow: auto; }
</style>
