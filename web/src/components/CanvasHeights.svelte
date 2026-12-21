<script lang="ts">
  // Draws nothing: from inside a CanvasSurface, hands the canvas the heights
  // its cards are drawn at, for laying them out (Arrange). A card that has
  // never been on screen has no height yet.
  import { getCanvas } from 'mica/canvas';

  let { onready }: { onready: (heightOf: (id: string) => number | undefined) => void } = $props();
  const canvas = getCanvas();
  $effect(() => onready((id) => canvas?.items.get(id)?.rect.height || undefined));
</script>
