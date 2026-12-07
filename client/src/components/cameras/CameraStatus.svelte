<script lang="ts">
  import type { Translate } from '../../core/i18n.js'
  import type { Camera } from '../../core/types.js'

  let { state, t }: { state: Camera['connection']; t: Translate } = $props()
</script>

<span class="badge" data-state={state}>{t(state)}</span>
